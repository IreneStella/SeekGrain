use std::collections::{HashMap, HashSet};
use crate::browse::Category;

pub const CLOSE: f64 = 2.5;
const CUTOFFS: [(usize, f64); 5] = [
    (1_000, 3.0),
    (5_000, 3.5),
    (30_000, 4.0),
    (300_000, 4.5),
    (3_000_000, 5.0),
];
pub const OPEN_CLOSE: f64 = 3.5;
pub const MIN_FILES: usize = 30;
pub const FEW_CLOSE: f64 = 2.0;
const PRIOR_FILES: f64 = 30.0;
// Fixed prior for open searches. A live cross-kind variance lets an unrelated
// file change the decision even when every score of this kind stays identical.
const PRIOR_SPREAD: f64 = 0.031;
const MAX_REFERENCES: usize = 6;
const MIN_SPREAD: f64 = 0.01;
const MAD_TO_SPREAD: f64 = 1.4826;

#[derive(Debug, PartialEq, Default)]
pub struct Ranked {
    pub files: Vec<(i64, f32)>,
    pub close: usize,
    /// Number of reference hits immediately following the strong prefix.
    pub nearest: usize,
    pub reasons: HashMap<i64, Reason>,
    pub at: HashMap<i64, u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Words,
    Meaning,
    FewFiles,
    Clues,
    SoundLike,
}

impl Ranked {
    pub fn remove_promoted_references(&mut self, promoted: &HashSet<i64>) {
        self.nearest = self.files[self.close..self.close + self.nearest]
            .iter()
            .filter(|(id, _)| !promoted.contains(id))
            .count();
    }

    /// Keep the fused order within each tier. A frequent phrase proves that the
    /// text occurs, even when it says little about the subject of the file.
    pub fn include_literal(&mut self, literal: &HashSet<i64>) {
        if literal.is_empty() {
            return;
        }
        for &file in literal {
            self.reasons.insert(file, Reason::Words);
        }
        let tail = &mut self.files[self.close..];
        tail.sort_by_key(|(id, _)| !literal.contains(id));
        self.close += tail.iter().take_while(|(id, _)| literal.contains(id)).count();
        self.nearest = 0;
    }

    /// References keep their order within the default part, including sound hints.
    pub fn split_references(&mut self) {
        let strong = |id: i64| matches!(self.reasons.get(&id), Some(Reason::Meaning | Reason::Words | Reason::Clues));
        let end = self.close + self.nearest;
        self.files[..end].sort_by_key(|&(id, _)| !strong(id));
        self.close = self.files[..end].iter().take_while(|&&(id, _)| strong(id)).count();
        self.nearest = end - self.close;
    }

    pub fn choose_nearest(&mut self, population: usize, word_margins: &HashMap<i64, f64>, category: impl Fn(i64) -> Option<Category>) {
        let visual = |id| matches!(category(id), Some(Category::Image | Category::Video));
        let supported = |file, score| supports_reference(category(file), score);
        // In a small visual library the legacy "close" prefix includes *every* image.
        // Keep word evidence and supported outliers. A merely similar picture belongs in the reference tier.
        if population < MIN_FILES && self.files.iter().all(|&(id, _)| visual(id)) {
            // The winning reason is only one piece of evidence. Keep the literal matches
            // already accepted by words::margins when visual evidence alone would be demoted.
            for &(id, score) in &self.files {
                let visual_match = self.reasons.get(&id) == Some(&Reason::Meaning) && supported(id, score);
                if word_margins.contains_key(&id) && !visual_match {
                    self.reasons.insert(id, Reason::Words);
                }
            }
            let strong = |&(id, score): &(i64, f32)| match self.reasons.get(&id) {
                Some(Reason::Words) => true,
                Some(Reason::Meaning) => supported(id, score),
                _ => false,
            };
            self.files.sort_by_key(|hit| !strong(hit));
            self.close = self.files.iter().take_while(|hit| strong(hit)).count();
            for &(id, _) in &self.files[self.close..] {
                self.reasons.insert(id, Reason::FewFiles);
            }
        }
        if self.close == 0 {
            // Similar frames can have a modest z even when their raw similarities are substantial.
            // A group can qualify for reference, never promote its members to high confidence.
            let visual_group = self.files.len() >= 3
                && self.files[..3].iter().all(|&(id, score)| score >= 0.68 && visual(id));
            self.nearest = self.files.iter().take(MAX_REFERENCES).take_while(|&&(id, score)| {
                supported(id, score) || (visual_group && score >= 0.68 && visual(id))
            }).count();
            for &(id, _) in &self.files[..self.nearest] {
                self.reasons.remove(&id);
            }
        }
    }

    pub fn all_close(files: Vec<(i64, f32)>) -> Self {
        let close = files.len();
        Self {
            files,
            close,
            ..Self::default()
        }
    }
}

fn supports_reference(kind: Option<Category>, score: f32) -> bool {
    match kind {
        Some(Category::Image) => score >= 0.67,
        Some(Category::Video) => score >= 0.70,
        Some(Category::Document) => score >= 0.72,
        _ => false,
    }
}

/// One file is its own median. With two, both are exactly one MAD from
/// the median (or tied). Neither sample can identify a local outlier.
/// Use a fixed per-kind floor, independent of the other kinds in this index.
/// This supports a reference only, never a strong match. For recordings
/// ordinary text similarity alone does not distinguish related sounds.
fn supports_sparse_reference(kind: Option<Category>, score: f32) -> bool {
    match kind {
        Some(Category::Image) => score >= 0.74,
        Some(Category::Video | Category::Code) => score >= 0.76,
        Some(Category::Document) => supports_reference(kind, score),
        Some(Category::Audio) | None => false,
    }
}

fn median(values: &mut [f64]) -> f64 {
    let middle = values.len() / 2;
    let (_, &mut at, _) = values.select_nth_unstable_by(middle, f64::total_cmp);
    if values.len() % 2 == 1 {
        at
    } else {
        let below = values[..middle].iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (at + below) / 2.0
    }
}

struct Usual {
    count: f64,
    middle: f64,
    variance: f64,
}

impl Usual {
    fn of(mut scores: Vec<f64>) -> Self {
        let middle = median(&mut scores);
        let mut distances: Vec<f64> = scores.iter().map(|score| (score - middle).abs()).collect();
        let spread = median(&mut distances) * MAD_TO_SPREAD;
        Self {
            count: scores.len() as f64,
            middle,
            variance: spread * spread,
        }
    }
}

/// The least z to count as close: raised when the query chose no kind (every kind competes), lowered for a
/// chosen kind with few files in scope judged against the whole index (`FEW_CLOSE`).
fn close_line(searched: usize, open: bool, few_judged: bool) -> f64 {
    if open {
        cutoff(searched).max(OPEN_CLOSE)
    } else if few_judged {
        FEW_CLOSE
    } else {
        cutoff(searched)
    }
}

pub fn cutoff(files: usize) -> f64 {
    CUTOFFS
        .iter()
        .rev()
        .find(|&&(from, _)| files >= from)
        .map_or(CLOSE, |&(_, cutoff)| cutoff)
}

#[cfg(test)]
pub(crate) mod coverage_ab {
    use std::{
        cell::RefCell,
        collections::HashMap,
        sync::atomic::{AtomicBool, Ordering},
    };

    static ON: AtomicBool = AtomicBool::new(false);
    /// DigUp's `Searcher.wordWeight`.
    pub const WEIGHT: f64 = 2.0;

    thread_local! {
        pub static SHARES: RefCell<HashMap<i64, f64>> = RefCell::new(HashMap::new());
    }

    pub fn set(on: bool) {
        ON.store(on, Ordering::SeqCst);
    }

    pub fn on() -> bool {
        ON.load(Ordering::SeqCst)
    }

    pub fn bonus(file: i64) -> f64 {
        if !on() {
            return 0.0;
        }
        SHARES.with(|shares| shares.borrow().get(&file).map_or(0.0, |share| WEIGHT * share.powf(1.5)))
    }
}

pub const SOUND_BIAS: f64 = 2.0;

#[cfg(test)]
thread_local! {
    static MEASURED: std::cell::RefCell<HashMap<i64, f64>> = std::cell::RefCell::new(HashMap::new());
}

#[cfg(test)]
pub fn measured_z(file: i64) -> Option<f64> {
    MEASURED.with(|all| all.borrow().get(&file).copied().filter(|z| z.is_finite()))
}

#[cfg(test)]
pub fn rank(scored: &[(i64, i64, f32)], among: &[(i64, i64, f32)], by_words: &HashMap<i64, f64>, open: bool) -> Ranked {
    rank_with(scored, among, by_words, open, None, None)
}

/// `sounds`: the kind of recordings, when the words ask for a sound (`sound_words`); it only counts for an
/// open query, and only raises recordings by `SOUND_BIAS` (a hint, not a filter).
/// Text searches can include a bounded prefix for reference. Keep the
/// decision separate from the score used to merge the different kinds.
pub fn rank_with(
    scored: &[(i64, i64, f32)],
    among: &[(i64, i64, f32)],
    by_words: &HashMap<i64, f64>,
    open: bool,
    sounds: Option<i64>,
    literal: Option<&HashSet<i64>>,
) -> Ranked {
    let raised = |kind: i64| if open && sounds == Some(kind) { SOUND_BIAS } else { 0.0 };
    let mut by_kind: HashMap<i64, Vec<f64>> = HashMap::new();
    for &(_, kind, score) in among {
        by_kind.entry(kind).or_default().push(f64::from(score));
    }
    let kinds: HashMap<i64, Usual> = by_kind
        .into_iter()
        .map(|(kind, scores)| (kind, Usual::of(scores)))
        .collect();
    let all = (!open && kinds.values().any(|usual| usual.count < 2.0))
        .then(|| Usual::of(among.iter().map(|&(_, _, score)| f64::from(score)).collect()));
    let (spread, counted) = kinds
        .values()
        .filter(|usual| usual.count >= 2.0)
        .fold((0.0, 0.0), |(spread, counted), usual| {
            (spread + usual.variance * usual.count, counted + usual.count)
        });
    let prior = if open {
        PRIOR_SPREAD * PRIOR_SPREAD
    } else if counted > 0.0 {
        spread / counted
    } else {
        0.0
    };

    let unscored: Vec<i64> = {
        let listed: std::collections::HashSet<i64> = scored.iter().map(|&(file, _, _)| file).collect();
        by_words.keys().copied().filter(|file| !listed.contains(file)).collect()
    };
    let searched = scored.len() + unscored.len();
    let few = searched < MIN_FILES;
    let judged = among.len() >= MIN_FILES;
    let line = if open { OPEN_CLOSE } else { close_line(searched, false, few && judged) };
    let mut counts = HashMap::<i64, usize>::new();
    if open {
        for &(_, kind, _) in scored {
            *counts.entry(kind).or_default() += 1;
        }
    }
    let words_at = |file: i64, line: f64| by_words.get(&file).map_or(f64::NEG_INFINITY, |margin| line + margin);
    struct Candidate {
        file: i64,
        score: f32,
        fused: f64,
        strong: bool,
        // Only vector candidates can start or extend a reference group.
        evidence: Option<(i64, f64)>,
    }
    let mut reasons: HashMap<i64, Reason> = unscored.iter().map(|&file| (file, Reason::Words)).collect();
    let mut measured: Vec<Candidate> = scored
        .iter()
        .map(|&(file, kind, score)| {
            let own = &kinds[&kind];
            let middle = if own.count >= 2.0 {
                own.middle
            } else {
                all.as_ref().map_or(own.middle, |all| all.middle)
            };
            let variance = (own.variance * own.count + PRIOR_FILES * prior) / (own.count + PRIOR_FILES);
            let z = (f64::from(score) - middle) / variance.sqrt().max(MIN_SPREAD) + raised(kind);
            #[cfg(test)]
            let z = z + coverage_ab::bonus(file);
            let line = if open { close_line(counts[&kind], true, false) } else { line };
            let words = words_at(file, line);
            let category = crate::store::category_from_code(kind);
            let small_visual = open && literal.is_some() && own.count < MIN_FILES as f64
                && matches!(category, Some(Category::Image | Category::Video));
            let semantic = z >= line && (!small_visual || supports_reference(category, score));
            let reason = if words > f64::NEG_INFINITY && (words >= z || (small_visual && !semantic)) {
                Some(Reason::Words)
            } else if semantic && raised(kind) > 0.0 && z - raised(kind) < line {
                Some(Reason::SoundLike)
            } else if semantic {
                Some(Reason::Meaning)
            } else {
                (!open && few).then_some(Reason::FewFiles)
            };
            if let Some(reason) = reason {
                reasons.insert(file, reason);
            }
            Candidate {
                file,
                score,
                fused: z.max(words),
                strong: semantic || words >= line || (small_visual && by_words.contains_key(&file)) || (!open && few && !judged),
                evidence: Some((kind, z)),
            }
        })
        .collect();
    for file in unscored {
        let words = words_at(file, line);
        measured.push(Candidate {
            file,
            score: 0.0,
            fused: words,
            strong: words >= line || (!open && few && !judged),
            evidence: None,
        });
    }
    measured.sort_unstable_by(|a, b| {
        b.strong.cmp(&a.strong).then_with(|| b.fused.total_cmp(&a.fused)).then(a.file.cmp(&b.file))
    });
    #[cfg(test)]
    MEASURED.with(|all| *all.borrow_mut() = measured.iter().map(|hit| (hit.file, hit.fused)).collect());

    let mut ranked = Ranked {
        files: measured.iter().map(|hit| (hit.file, hit.score)).collect(),
        close: measured.iter().take_while(|hit| hit.strong).count(),
        nearest: 0,
        reasons,
        at: HashMap::new(),
    };
    if let Some(literal) = literal {
        ranked.include_literal(literal);
        // The sound prompt scores recordings only. A merely similar still
        // frame or paragraph supplies no evidence of an audible event.
        if open && sounds.is_none() {
            // Never bridge a gap within a kind. A neighbor can follow an
            // outlier only when there are enough files to establish one.
            let mut prefixes = HashMap::new();
            for hit in &measured {
                let Some((kind, _)) = hit.evidence else { continue };
                if hit.strong || literal.contains(&hit.file) {
                    prefixes.insert(kind, (0, 0.0));
                }
            }
            let mut references = HashSet::new();
            for hit in &measured {
                let Some((kind, z)) = hit.evidence else { continue };
                let (left, lead) = prefixes.entry(kind).or_insert((MAX_REFERENCES, z));
                if *left == 0 {
                    continue;
                }
                let category = crate::store::category_from_code(kind);
                let own = &kinds[&kind];
                // Count indexed files, not matching slots or survivors of a date filter.
                if own.count < 3.0 {
                    if supports_sparse_reference(category, hit.score) {
                        references.insert(hit.file);
                        *left -= 1;
                    } else {
                        *left = 0;
                    }
                    continue;
                }
                let visual = matches!(category, Some(Category::Image | Category::Video));
                // A visual match below the usual line needs both high raw
                // similarity and an outlier against the unpooled spread.
                let local = (f64::from(hit.score) - own.middle) / own.variance.sqrt().max(MIN_SPREAD);
                // Check the geometric mean against the ordinary reference
                // line so that shrinkage alone cannot make a diffuse group
                // look distinctive. Video scores come from a max over slots.
                let supported = z >= CLOSE && z * local >= CLOSE * CLOSE;
                let distinct = visual && hit.score >= 0.72 && z >= FEW_CLOSE
                    && local >= if category == Some(Category::Video) { FEW_CLOSE } else { CLOSE };
                // Keep a cluster together only within one spread of its leader.
                let neighbor = visual && *left < MAX_REFERENCES && hit.score >= 0.68 && z >= *lead - 1.0;
                if supports_reference(category, hit.score) && (supported || distinct || neighbor) {
                    references.insert(hit.file);
                    *left -= 1;
                } else {
                    *left = 0;
                }
            }
            ranked.files[ranked.close..].sort_by_key(|(id, _)| !references.contains(id));
            ranked.nearest = references.len();
        }
    }
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: i64 = 0;

    fn spread(first: i64, count: usize, kind: i64, low: f32, high: f32) -> Vec<(i64, i64, f32)> {
        (0..count)
            .map(|n| {
                (
                    first + n as i64,
                    kind,
                    low + (high - low) * n as f32 / (count - 1).max(1) as f32,
                )
            })
            .collect()
    }

    fn ids(ranked: &Ranked) -> Vec<i64> {
        ranked.files.iter().map(|(file, _)| *file).collect()
    }

    fn rank(scored: &[(i64, i64, f32)]) -> Ranked {
        super::rank(scored, scored, &HashMap::new(), true)
    }

    fn close(ranked: &Ranked) -> Vec<i64> {
        let mut close: Vec<i64> = ranked.files[..ranked.close].iter().map(|(file, _)| *file).collect();
        close.sort_unstable();
        close
    }

    #[test]
    fn filter_keeps_close_matches() {
        let mut photos = spread(0, 200, PICTURE, 0.50, 0.70);
        let matches: Vec<_> = (0..7).map(|n| (1_000 + n, PICTURE, 0.74 + 0.01 * n as f32)).collect();
        photos.extend(&matches);
        let mut index = photos.clone();
        index.extend(spread(2_000, 60, PICTURE, 0.56, 0.60));

        let unfiltered = super::rank(&index, &index, &HashMap::new(), false);
        let wanted: Vec<i64> = matches.iter().map(|&(file, _, _)| file).collect();
        assert_eq!(close(&unfiltered), wanted);
        let filtered = super::rank(&photos, &index, &HashMap::new(), false);
        assert_eq!(close(&filtered), wanted);
        assert!(ids(&filtered).iter().all(|&file| file < 2_000));
        assert_eq!(close(&super::rank(&photos, &photos, &HashMap::new(), false)), vec![1_006]);
    }

    #[test]
    fn a_query_open_to_every_kind_needs_a_clearer_match() {
        // 400 ordinary files and one at z ~ 3 (below 1 000 files the usual line is 2.5).
        let mut scored = spread(0, 400, PICTURE, 0.40, 0.60);
        let usual = super::Usual::of(scored.iter().map(|&(_, _, score)| f64::from(score)).collect());
        let at = |z: f64| (usual.middle + z * usual.variance.sqrt()) as f32;
        scored.push((1_000, PICTURE, at(3.0)));
        scored.push((1_001, PICTURE, at(4.0)));
        let among = scored.clone();
        assert_eq!(close(&super::rank(&scored, &among, &HashMap::new(), false)), vec![1_000, 1_001]);
        assert_eq!(close(&super::rank(&scored, &among, &HashMap::new(), true)), vec![1_001]);
        // A match on all the words still counts, above the higher line.
        let words = HashMap::from([(7, 0.5)]);
        let ranked = super::rank(&scored, &among, &words, true);
        assert_eq!(close(&ranked), vec![7, 1_001]);
        assert_eq!(ranked.reasons.get(&7), Some(&Reason::Words));
    }

    #[test]
    fn order_follows_scores() {
        let mut scored: Vec<_> = (0..120)
            .map(|n| (n, PICTURE, ((n * 37) % 101) as f32 / 400.0))
            .collect();
        scored.push((500, PICTURE, 0.9));
        let ranked = rank(&scored);
        assert!(ranked.files.windows(2).all(|pair| pair[0].1 >= pair[1].1));
    }

    #[test]
    fn nothing_close_without_outlier() {
        let ranked = rank(&spread(0, 400, PICTURE, 0.05, 0.15));
        assert_eq!((ranked.close, ranked.files.len()), (0, 400));
    }

    #[test]
    fn equal_scores() {
        let scored: Vec<_> = (0..50).rev().map(|n| (n, PICTURE, 0.2)).collect();
        let ranked = rank(&scored);
        assert_eq!(ranked.close, 0);
        assert_eq!(ids(&ranked), (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn a_few_files_in_scope_are_judged_against_the_whole_index() {
        const VIDEO: i64 = 1;
        // 300 pictures and 12 videos indexed; a search limited to videos, one of which matches clearly.
        let mut among = spread(0, 300, PICTURE, 0.40, 0.60);
        let mut videos = spread(1_000, 11, VIDEO, 0.45, 0.55);
        videos.push((2_000, VIDEO, 0.80));
        among.extend(&videos);
        let ranked = super::rank(&videos, &among, &HashMap::new(), false);
        assert_eq!(close(&ranked), vec![2_000]);
        assert_eq!(ranked.files.len(), 12);
        assert_eq!(ranked.reasons.get(&2_000), Some(&Reason::Meaning));
        assert_eq!(ranked.reasons.get(&1_000), Some(&Reason::FewFiles));
        // None of them matches: nothing is close, all are still listed (for reference).
        let unmatched = spread(1_000, 12, VIDEO, 0.45, 0.55);
        let mut among = spread(0, 300, PICTURE, 0.40, 0.60);
        among.extend(&unmatched);
        let ranked = super::rank(&unmatched, &among, &HashMap::new(), false);
        assert_eq!((ranked.close, ranked.files.len()), (0, 12));
    }

    #[test]
    fn a_chosen_kind_with_few_files_has_a_lower_line_only_when_judged() {
        assert_eq!(close_line(12, false, true), FEW_CLOSE);
        assert_eq!(close_line(12, false, false), CLOSE);
        assert_eq!(close_line(12, true, true), OPEN_CLOSE);
        assert_eq!(close_line(5_000, false, false), cutoff(5_000));
        // Twelve videos among 300 pictures: one stands out a little (z between FEW_CLOSE and CLOSE) and is close.
        let mut among = spread(0, 300, PICTURE, 0.40, 0.60);
        let mut videos = spread(1_000, 11, 1, 0.45, 0.55);
        videos.push((2_000, 1, 0.655)); // z about 2.26: over FEW_CLOSE, under CLOSE
        among.extend(&videos);
        let ranked = super::rank(&videos, &among, &HashMap::new(), false);
        assert_eq!(close(&ranked), vec![2_000]);
    }

    #[test]
    fn a_search_for_a_sound_raises_recordings_only_when_open() {
        const AUDIO: i64 = 2;
        const DOCUMENT: i64 = 3;
        // A sound search raises every recording a little; the right one is only a little above the others.
        let mut among = spread(0, 200, DOCUMENT, 0.40, 0.60);
        among.push((900, DOCUMENT, 0.70));
        among.extend(spread(1_000, 30, AUDIO, 0.60, 0.68));
        among.push((2_000, AUDIO, 0.71));
        let plain = super::rank_with(&among, &among, &HashMap::new(), true, None, None);
        assert_eq!(ids(&plain)[0], 900);
        let sound = super::rank_with(&among, &among, &HashMap::new(), true, Some(AUDIO), None);
        assert_eq!(ids(&sound)[0], 2_000);
        // A chosen kind of file is never changed by the hint.
        let typed = super::rank_with(&among, &among, &HashMap::new(), false, Some(AUDIO), None);
        assert_eq!(ids(&typed), ids(&super::rank_with(&among, &among, &HashMap::new(), false, None, None)));
    }

    #[test]
    fn a_recording_close_only_through_the_raise_sounds_alike() {
        const AUDIO: i64 = 2;
        const DOCUMENT: i64 = 3;
        let mut among = spread(0, 200, DOCUMENT, 0.40, 0.60);
        among.push((900, DOCUMENT, 0.90));
        among.extend(spread(1_000, 30, AUDIO, 0.60, 0.68));
        // With a fixed prior, 0.775 already qualifies without the hint.
        // Exercise both sides of the unassisted line.
        among.push((2_000, AUDIO, 0.73));
        among.push((2_002, AUDIO, 0.775));
        among.push((2_001, AUDIO, 0.95));
        let plain = super::rank_with(&among, &among, &HashMap::new(), true, None, None);
        let sound = super::rank_with(&among, &among, &HashMap::new(), true, Some(AUDIO), None);
        assert!(!close(&plain).contains(&2_000) && close(&sound).contains(&2_000), "the example needs a raise to matter");
        assert_eq!(sound.reasons.get(&2_000), Some(&Reason::SoundLike));
        assert_eq!(sound.reasons.get(&2_001), Some(&Reason::Meaning));
        assert!(close(&plain).contains(&2_002));
        assert_eq!(sound.reasons.get(&2_002), Some(&Reason::Meaning));
        assert_eq!(sound.reasons.get(&900), Some(&Reason::Meaning));
        assert_eq!(plain.reasons.get(&2_001), Some(&Reason::Meaning));
    }

    #[test]
    fn an_index_too_small_to_judge_lists_every_file() {
        let few = spread(0, 12, PICTURE, 0.45, 0.55);
        let ranked = super::rank(&few, &few, &HashMap::new(), false);
        assert_eq!(ranked.close, 12);
        assert!(few.iter().all(|(file, ..)| ranked.reasons.get(file) == Some(&Reason::FewFiles)));
    }

    #[test]
    fn frequent_content_preserves_order_and_does_not_promote_neighbors() {
        let mut ranked = Ranked {
            files: vec![(4, 0.72), (1, 0.71), (3, 0.68), (2, 0.67)],
            nearest: 2,
            ..Ranked::default()
        };
        ranked.include_literal(&HashSet::from([2, 1]));
        assert_eq!((ranked.close, ranked.nearest), (2, 0));
        assert_eq!(ids(&ranked), [1, 2, 4, 3]);
        assert_eq!(ranked.reasons, HashMap::from([(1, Reason::Words), (2, Reason::Words)]));
        ranked.include_literal(&HashSet::from([1, 3]));
        assert_eq!(ids(&ranked), [1, 2, 3, 4]);
        assert_eq!(ranked.close, 3);
    }

    #[test]
    fn textual_reference_page_stops_at_weak_evidence_and_keeps_the_tail() {
        let mut ranked = Ranked {
            files: vec![(1, 0.73), (2, 0.71), (3, 0.62), (4, 0.75)],
            ..Ranked::default()
        };
        ranked.choose_nearest(90, &HashMap::new(), |_| Some(Category::Video));
        assert_eq!((ranked.close, ranked.nearest), (0, 2));
        assert_eq!(ids(&ranked), [1, 2, 3, 4]);

        let mut repeated = Ranked {
            files: (0..40).map(|id| (id, 0.74)).collect(),
            ..Ranked::default()
        };
        repeated.choose_nearest(40, &HashMap::new(), |_| Some(Category::Image));
        assert_eq!((repeated.nearest, repeated.files.len()), (6, 40));
    }

    #[test]
    fn a_small_visual_library_keeps_literal_matches_and_suppresses_unrelated_images() {
        let mut ranked = Ranked::all_close(vec![(1, 0.64), (2, 0.63)]);
        ranked.reasons.insert(1, Reason::FewFiles);
        ranked.reasons.insert(2, Reason::Words);
        ranked.choose_nearest(2, &HashMap::new(), |_| Some(Category::Image));
        assert_eq!(close(&ranked), [2]);
        let mut unrelated = Ranked::all_close(vec![(1, 0.63)]);
        unrelated.choose_nearest(1, &HashMap::new(), |_| Some(Category::Image));
        assert_eq!((unrelated.close, unrelated.nearest), (0, 0));
    }

    #[test]
    fn accepted_word_evidence_rescues_only_its_own_file() {
        let mut ranked = Ranked::all_close(vec![(1, 0.60), (2, 0.69), (3, 0.62), (4, 0.55)]);
        ranked.reasons = HashMap::from([(1, Reason::Meaning), (2, Reason::Meaning), (3, Reason::Meaning), (4, Reason::FewFiles)]);
        let margins = HashMap::from([(2, 1.0), (3, 0.0), (4, -0.5)]);
        ranked.choose_nearest(29, &margins, |_| Some(Category::Image));
        assert_eq!(ids(&ranked), [2, 3, 4, 1]);
        assert_eq!(ranked.close, 3);
        assert_eq!(ranked.reasons[&1], Reason::FewFiles);
        assert_eq!(ranked.reasons[&2], Reason::Meaning);
        assert_eq!(ranked.reasons[&3], Reason::Words);
        assert_eq!(ranked.reasons[&4], Reason::Words);
    }

    #[test]
    fn sparse_neighbors_cannot_borrow_support_from_the_leader() {
        for (kind, floor) in [(0, 0.74_f32), (1, 0.76), (3, 0.72), (4, 0.76)] {
            let pair = [(1, kind, floor), (2, kind, floor - 0.001)];
            let empty = HashSet::new();
            let r = rank_with(&pair, &pair, &HashMap::new(), true, None, Some(&empty));
            assert_eq!((r.close, r.nearest), (0, 1));
            assert_eq!(ids(&r), [1, 2]);
            let r = rank_with(&pair[1..], &pair, &HashMap::new(), true, None, Some(&empty));
            assert_eq!((r.close, r.nearest), (0, 0));
        }
    }

    #[test]
    fn sparse_text_matches_are_references_and_do_not_depend_on_other_kinds() {
        for kind in 0..=4 {
            for count in [1, 2] {
                let mut own = vec![(1, kind, 0.91)];
                if count == 2 {
                    own.push((2, kind, 0.41));
                }
                for other in [0, 1, 29, 400] {
                    let mut files = own.clone();
                    let different = (kind + 1) % 5;
                    if other > 0 {
                        files.extend(spread(100, other - 1, different, 0.40, 0.55));
                        files.push((80, different, 0.96));
                    }
                    for _ in 0..2 {
                        files.reverse();
                        let mut r = rank_with(&files, &files, &HashMap::new(), true, None, Some(&HashSet::new()));
                        r.split_references();
                        let references = &ids(&r)[r.close..r.close + r.nearest];
                        assert_eq!(references.contains(&1), kind != 2, "kind={kind} count={count} other={other}");
                        assert!(!references.contains(&2));
                        assert!(!r.reasons.contains_key(&1));
                        if other > 2 {
                            assert_eq!(close(&r), [80]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn sparse_text_matches_require_individual_support_and_an_ordinary_query() {
        for kind in 0..=4 {
            let ordinary = |scored: &[_], among: &[_]| {
                rank_with(scored, among, &HashMap::new(), true, None, Some(&HashSet::new()))
            };
            for score in [0.39, 0.92] {
                let pair = [(2, kind, score), (1, kind, score)];
                for n in 1..=2 {
                    let files = &pair[..n];
                    let r = ordinary(files, files);
                    assert_eq!((r.close, r.nearest), (0, if kind != 2 && score > 0.9 { n } else { 0 }));
                    if n == 2 {
                        assert_eq!(ids(&r), [1, 2]);
                    }
                    let attached = rank_with(files, files, &HashMap::new(), true, None, None);
                    assert_eq!((attached.close, attached.nearest), (0, 0));
                    let sound = rank_with(files, files, &HashMap::new(), true, Some(2), Some(&HashSet::new()));
                    assert_eq!((sound.close, sound.nearest), (0, 0));
                    // A date restriction does not erase the rest of the statistical population.
                    let all = [(2, kind, score), (1, kind, score), (3, kind, score)];
                    let filtered = ordinary(files, &all);
                    assert_eq!((filtered.close, filtered.nearest), (0, 0));
                }
            }
        }
    }

    #[test]
    fn sparse_recordings_need_more_than_ordinary_text_similarity() {
        for score in [0.71, 0.83, 1.0] {
            let pair = [(1, 2, score), (2, 2, 0.49)];
            for n in 1..=2 {
                let files = &pair[..n];
                let r = rank_with(files, files, &HashMap::new(), true, None, Some(&HashSet::new()));
                assert_eq!((r.close, r.nearest), (0, 0));
                assert_eq!(ids(&r)[0], 1);
                let literal = HashSet::from([1]);
                let r = rank_with(files, files, &HashMap::new(), true, None, Some(&literal));
                assert_eq!(close(&r), [1]);
                assert_eq!(r.nearest, 0);
            }
        }
    }

    #[test]
    fn open_references_are_local_even_across_population_boundaries() {
        // One clear photo, one locally supported video. A high recording
        // can neither take the video's place nor stop its prefix.
        let mut videos = spread(20, 5, 1, 0.64, 0.66);
        videos.push((25, 1, 0.73));
        let mut photos = spread(100, 19, 0, 0.48, 0.66);
        photos.push((119, 0, 0.93));
        for extra in [0, 3, 4, 5, 80] {
            let mut pool = videos.clone();
            pool.extend(&photos);
            pool.extend(spread(200, extra, 3, 0.02, 0.65));
            for reverse in [false, true] {
                if reverse {
                    pool.reverse();
                }
                let r = rank_with(&pool, &pool, &HashMap::new(), true, None, Some(&HashSet::new()));
                assert_eq!(r.reasons[&119], Reason::Meaning);
                assert!(ids(&r)[..r.close].contains(&119));
                assert_eq!(&ids(&r)[r.close..r.close + r.nearest], &[25]);
                assert_eq!(ids(&r).into_iter().collect::<HashSet<_>>().len(), pool.len());
            }
        }
        let alone = rank_with(&videos, &videos, &HashMap::new(), true, None, Some(&HashSet::new()));
        assert_eq!((alone.close, alone.nearest), (0, 1));
        let sound = rank_with(&videos, &videos, &HashMap::new(), true, Some(2), Some(&HashSet::new()));
        assert_eq!((sound.close, sound.nearest), (0, 0));
        let mut other = spread(300, 31, 2, 0.57, 0.60);
        other.push((331, 2, 0.646));
        other.extend(videos);
        other.push((26, 1, 0.728));
        let mixed = rank_with(&other, &other, &HashMap::new(), true, None, Some(&HashSet::new()));
        assert_eq!(mixed.close, 0);
        assert_eq!(&ids(&mixed)[..mixed.nearest], &[25, 26]);
    }

    #[test]
    fn text_promotions_are_local_and_do_not_give_other_kinds_a_quota() {
        let mut pool = spread(0, 40, 0, 0.60, 0.62);
        pool.push((40, 0, 0.67));
        pool.extend(spread(50, 12, 1, 0.45, 0.57));
        pool.extend(spread(100, 12, 2, 0.55, 0.61));
        pool.push((150, 3, 0.49));
        let words = HashMap::from([(150, -0.5), (151, -0.5)]);
        let ranked = rank_with(&pool, &pool, &words, true, None, Some(&HashSet::from([150, 151])));
        assert_eq!(close(&ranked), [150, 151]);
        assert_eq!(ranked.nearest, 1);
        assert_eq!(ids(&ranked)[2], 40);
        assert_eq!(ranked.reasons[&151], Reason::Words);
        let empty = rank_with(&pool[41..], &pool, &HashMap::new(), true, None, Some(&HashSet::new()));
        assert_eq!((empty.close, empty.nearest), (0, 0));
    }
}
