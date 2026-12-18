use std::collections::{BTreeMap, HashMap, HashSet};

const WORD_BASE: f64 = 2.5;
const CUTOFFS: [(usize, f64); 5] = [
    (1_000, 3.0),
    (5_000, 3.5),
    (30_000, 4.0),
    (300_000, 4.5),
    (3_000_000, 5.0),
];
// Word evidence uses the existing population-dependent calibration offsets.
const OPEN_WORD_BASE: f64 = 3.5;
const MIN_FILES: usize = 30;
const FEW_WORD_BASE: f64 = 2.0;
const PRIOR_FILES: f64 = 30.0;
// Fixed prior for open searches. A live cross-kind variance lets an unrelated
// file change the decision even when every score of this kind stays identical.
const PRIOR_SPREAD: f64 = 0.031;
const MIN_SPREAD: f64 = 0.01;
const MAD_TO_SPREAD: f64 = 1.4826;

#[derive(Debug, PartialEq, Default)]
pub struct Ranked {
    pub files: Vec<(i64, f32)>,
    pub reasons: HashMap<i64, Reason>,
    pub at: HashMap<i64, u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Words,
    Meaning,
    Clues,
    /// The recording was scored with the sound prompt.
    SoundLike,
}

/// Evidence independent of the model, including files without a vector.
#[derive(Default)]
pub struct Direct {
    pub names: HashSet<i64>,
    pub clues: HashMap<i64, f64>,
    pub literal: HashSet<i64>,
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

fn word_baseline(searched: usize, open: bool, few_judged: bool) -> f64 {
    if open {
        cutoff(searched).max(OPEN_WORD_BASE)
    } else if few_judged {
        FEW_WORD_BASE
    } else {
        cutoff(searched)
    }
}

fn cutoff(files: usize) -> f64 {
    CUTOFFS
        .iter()
        .rev()
        .find(|&&(from, _)| files >= from)
        .map_or(WORD_BASE, |&(_, cutoff)| cutoff)
}

// Preserve the recording bias for open sound queries.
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
    rank_with(scored, among, by_words, open, None, &Direct::default())
}

/// `sounds`: the kind of recordings, when the words ask for a sound (`sound_words`); it only counts for an
/// open query, and only raises recordings by `SOUND_BIAS` (a hint, not a filter).
pub fn rank_with(
    scored: &[(i64, i64, f32)],
    among: &[(i64, i64, f32)],
    by_words: &HashMap<i64, f64>,
    open: bool,
    sounds: Option<i64>,
    direct: &Direct,
) -> Ranked {
    let raised = |kind: i64| if open && sounds == Some(kind) { SOUND_BIAS } else { 0.0 };
    let mut by_kind: HashMap<i64, Vec<f64>> = HashMap::new();
    for &(_, kind, score) in among {
        by_kind.entry(kind).or_default().push(f64::from(score));
    }
    let kinds: BTreeMap<i64, Usual> = by_kind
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
        let listed: HashSet<i64> = scored.iter().map(|&(file, _, _)| file).collect();
        by_words.keys().copied().filter(|file| !listed.contains(file)).collect()
    };
    let searched = scored.len() + unscored.len();
    let few = searched < MIN_FILES;
    let judged = among.len() >= MIN_FILES;
    let line = if open { OPEN_WORD_BASE } else { word_baseline(searched, false, few && judged) };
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
        name: bool,
        clue: f64,
        literal: bool,
    }
    let candidate = |file, score, fused| Candidate {
        file,
        score,
        fused,
        name: direct.names.contains(&file),
        clue: direct.clues.get(&file).copied().unwrap_or_default(),
        literal: direct.literal.contains(&file),
    };
    let mut reasons = HashMap::with_capacity(searched);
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
            let line = if open { word_baseline(counts[&kind], true, false) } else { line };
            let words = words_at(file, line);
            reasons.insert(file, if raised(kind) > 0.0 { Reason::SoundLike } else { Reason::Meaning });
            candidate(file, score, z.max(words))
        })
        .collect();
    for file in unscored {
        measured.push(candidate(file, 0.0, words_at(file, line)));
    }
    if !direct.names.is_empty() || !direct.clues.is_empty() {
        let mut seen: HashSet<_> = measured.iter().map(|hit| hit.file).collect();
        for &file in direct.names.iter().chain(direct.clues.keys()) {
            if seen.insert(file) {
                measured.push(candidate(file, 0.0, f64::NEG_INFINITY));
            }
        }
    }
    // One total order. Exact filename/stem, code evidence and literal content
    // are independently verifiable. Within equal evidence use the calibrated
    // fusion, then the stable file id. Raw similarities never break ties.
    measured.sort_unstable_by(|a, b| {
        b.name.cmp(&a.name)
            .then_with(|| b.clue.total_cmp(&a.clue))
            .then_with(|| b.literal.cmp(&a.literal))
            .then_with(|| b.fused.total_cmp(&a.fused))
            .then(a.file.cmp(&b.file))
    });
    #[cfg(test)]
    MEASURED.with(|all| *all.borrow_mut() = measured.iter().map(|hit| (hit.file, hit.fused)).collect());

    reasons.extend(by_words.keys().map(|&id| (id, Reason::Words)));
    reasons.extend(direct.clues.keys().map(|&id| (id, Reason::Clues)));
    reasons.extend(direct.names.iter().map(|&id| (id, Reason::Words)));
    Ranked {
        files: measured.iter().map(|hit| (hit.file, hit.score)).collect(),
        reasons,
        at: HashMap::new(),
    }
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
    fn all_candidates_survive_even_without_an_outlier() {
        let ranked = rank(&spread(0, 400, PICTURE, 0.05, 0.15));
        assert_eq!(ids(&ranked), (0..400).rev().collect::<Vec<_>>());
    }

    #[test]
    fn equal_scores() {
        let scored: Vec<_> = (0..50).rev().map(|n| (n, PICTURE, 0.2)).collect();
        let ranked = rank(&scored);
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
        assert_eq!(ranked.files.len(), 12);
        assert_eq!(ids(&ranked)[0], 2_000);
        assert_eq!(ranked.reasons.get(&1_000), Some(&Reason::Meaning));
    }

    #[test]
    fn a_chosen_kind_with_few_files_has_a_lower_line_only_when_judged() {
        assert_eq!(word_baseline(12, false, true), FEW_WORD_BASE);
        assert_eq!(word_baseline(12, false, false), WORD_BASE);
        assert_eq!(word_baseline(12, true, true), OPEN_WORD_BASE);
        assert_eq!(word_baseline(5_000, false, false), cutoff(5_000));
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
        let plain = super::rank_with(&among, &among, &HashMap::new(), true, None, &Direct::default());
        assert_eq!(ids(&plain)[0], 900);
        let sound = super::rank_with(&among, &among, &HashMap::new(), true, Some(AUDIO), &Direct::default());
        assert_eq!(ids(&sound)[0], 2_000);
        // A chosen kind of file is never changed by the hint.
        let typed = super::rank_with(&among, &among, &HashMap::new(), false, Some(AUDIO), &Direct::default());
        assert_eq!(ids(&typed), ids(&super::rank_with(&among, &among, &HashMap::new(), false, None, &Direct::default())));
    }

    #[test]
    fn a_partial_text_signal_competes_with_the_blended_query() {
        let mut scored = spread(0, 80, PICTURE, 0.4, 0.45);
        scored.push((100, PICTURE, 0.85));
        let words = HashMap::from([(0, 0.5), (200, -1.0)]);
        let r = super::rank(&scored, &scored, &words, true);
        assert_eq!(ids(&r)[0], 100);
        assert_eq!(r.reasons[&0], Reason::Words);
        assert_eq!(r.reasons[&200], Reason::Words);
        assert!(ids(&r).contains(&200));
    }

    #[test]
    fn exact_evidence_and_unembedded_files_share_one_order() {
        let mut pool = spread(0, 50, PICTURE, 0.30, 0.31);
        pool.push((90, PICTURE, 0.99));
        let direct = Direct {
            names: HashSet::from([100, 101]),
            clues: HashMap::from([(103, 7.0), (102, 7.0), (104, 8.0)]),
            literal: HashSet::from([110, 111]),
        };
        let words = HashMap::from([(110, -1.0), (111, 0.5)]);
        let check = |pool: &[_]| {
            let ranked = rank_with(pool, pool, &words, true, None, &direct);
            assert_eq!(&ids(&ranked)[..8], &[100, 101, 104, 102, 103, 111, 110, 90]);
            assert_eq!(ranked.reasons[&110], Reason::Words);
            assert_eq!(ranked.reasons[&104], Reason::Clues);
            assert_eq!(ranked.files.len(), pool.len() + 7);
            ids(&ranked)
        };
        let expected = check(&pool);
        pool.reverse();
        assert_eq!(check(&pool), expected);
    }

    #[test]
    fn open_types_compete_by_fusion_even_in_sparse_libraries() {
        let mut images = spread(0, 100, PICTURE, 0.30, 0.35);
        images.extend([(101, PICTURE, 0.50), (102, PICTURE, 0.51)]);
        for size in [1, 2, 3, 29, 30, 31, 100] {
            let mut pool = images.clone();
            pool.extend(spread(200, size, 1, 0.90, 0.91));
            let ranked = rank(&pool);
            assert_eq!(&ids(&ranked)[..2], &[102, 101]);
            assert_eq!(ranked.files.len(), pool.len());
            let fused: Vec<_> = ids(&ranked).into_iter().map(|id| measured_z(id).unwrap()).collect();
            assert!(fused.windows(2).all(|p| p[0] >= p[1]));
        }
    }

    #[test]
    fn sound_prompt_keeps_its_limitation_and_word_evidence() {
        let scored = [(1, 2, 0.8), (2, 2, 0.6), (3, 1, 0.6)];
        let words = HashMap::from([(2, 0.0)]);
        let r = rank_with(&scored, &scored, &words, true, Some(2), &Direct::default());
        assert_eq!(r.reasons[&1], Reason::SoundLike);
        assert_eq!(r.reasons[&2], Reason::Words);
        assert_eq!(r.reasons[&3], Reason::Meaning);
    }
}
