import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import { MEDIA_WITHDRAWN } from "./events";
import { useTauriEvent } from "./useTauriEvent";

export type TicketState = "asking" | "allowed" | "failed" | "withdrawn";


export function useMediaTicket(path: string, enabled = true) {
  const [ticket, setTicket] = useState<string | null>(null);
  const [state, setState] = useState<TicketState>(enabled ? "asking" : "failed");
  const current = useRef<string | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let live = true;
    let given: string | null = null;
    setTicket(null);
    setState("asking");
    api.allowPlaying(path).then(
      (granted) => {
        given = granted;
        if (!live) return void api.stopPlaying(granted).catch(() => {});
        current.current = granted;
        setTicket(granted);
        setState("allowed");
      },
      () => live && setState("failed"),
    );
    return () => {
      live = false;
      current.current = null;
      if (given) void api.stopPlaying(given).catch(() => {});
    };
  }, [path, enabled]);
  useTauriEvent<string>(MEDIA_WITHDRAWN, (token) => {
    if (token !== current.current) return;
    current.current = null;
    setTicket(null);
    setState("withdrawn");
  });
  return { ticket, state };
}

/** Stops a player and lets go of what it loaded (a removed element only pauses; its buffer stays until GC). */
export function releaseMedia(player: HTMLMediaElement | null) {
  if (!player) return;
  player.pause();
  player.removeAttribute("src");
  player.load();
}
