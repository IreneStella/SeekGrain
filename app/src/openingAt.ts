import type { MatchDetails, SearchHit } from "./api";


export function openingAt(hit: SearchHit, details: MatchDetails | null | undefined, heard: number | null = null): number | null {
  switch (hit.category) {
    case "document": {
      if (!hit.name.toLowerCase().endsWith(".pdf")) return null;
      const found = details?.snippets.find((snippet) => snippet.page !== null)?.page ?? null;
      const page = hit.reason === "words" ? (found ?? hit.at) : (hit.at ?? found ?? details?.closest?.page ?? null);
      return page !== null && page > 1 ? page : null;
    }
    case "video":
      return hit.at !== null && hit.at > 0 ? hit.at / 1000 : null;
    case "audio": {
      const at = heard ?? hit.at;
      return at !== null && at > 0 ? at / 1000 : null;
    }
    default:
      return null;
  }
}
