import { t } from "../i18n";
import { useEffect, useRef, useState } from "react";
import { api, mediaUrl } from "../api";
import { useLatest } from "../useLatest";
import { releaseMedia, useMediaTicket } from "../useMediaTicket";
import styles from "./AudioPlayer.module.css";

export const clock = (ms: number) => {
  const seconds = Math.floor(ms / 1000);
  const hours = Math.floor(seconds / 3600);
  const mm = String(Math.floor((seconds % 3600) / 60));
  const ss = String(seconds % 60).padStart(2, "0");
  return hours > 0 ? `${hours}:${mm.padStart(2, "0")}:${ss}` : `${mm}:${ss}`;
};


export function AudioPlayer({ path, at, search, label, onRefined }: {
  path: string;
  at: number | null;
  search: number | null;
  label: string;
  /** Told the refined moment, so the panel's match reason can name the same moment. */
  onRefined?: (at: number) => void;
}) {
  const { ticket, state } = useMediaTicket(path);
  const [failed, setFailed] = useState(false);
  const [refined, setRefined] = useState<{ path: string; search: number; at: number } | null>(null);
  const media = useRef<HTMLAudioElement>(null);
  const told = useLatest(onRefined);
  useEffect(() => setFailed(false), [path]);
  useEffect(() => {
    const player = media.current;
    return () => releaseMedia(player);
  }, [ticket]);
  useEffect(() => {
    if (search === null || at === null) return;
    let live = true;
    let asking = true;
    api.refineMoment(path, search).then(
      (moment) => {
        asking = false;
        if (!live || moment === null) return;
        setRefined({ path, search, at: moment });
        told.current?.(moment);
      },
      () => {
        asking = false;
      },
    );
    return () => {
      live = false;
      if (asking) void api.stopRefining(path, search).catch(() => {});
    };
  }, [path, search, at, told]);
  const moment = refined && refined.path === path && refined.search === search ? refined.at : at;
  useEffect(() => {
    const player = media.current;
    if (!player || moment === null || !player.paused || !Number.isFinite(player.duration)) return;
    player.currentTime = Math.min(moment / 1000, Math.max(0, player.duration - 0.25));
  }, [moment]);
  if (state === "withdrawn") return <p className={styles.moment}>{t("这个文件已不能播放：它所在的文件夹已移出索引，或附件已移除。")}</p>;
  if (failed || state === "failed") return null;
  return (
    <div className={styles.player}>
      {ticket !== null && (
        <audio
          ref={media}
          className={styles.audio}
          src={mediaUrl(ticket)}
          controls
          preload="metadata"
          aria-label={label}
          onLoadedMetadata={(e) => {
            const player = e.currentTarget;
            if (moment !== null && moment > 0 && Number.isFinite(player.duration)) player.currentTime = Math.min(moment / 1000, Math.max(0, player.duration - 0.25));
          }}
          onError={() => setFailed(true)}
        />
      )}
      {moment !== null && moment > 0 && (
        <p className={styles.moment} data-refined={moment !== at ? "" : undefined}>{t("从 {0} 开始播放", clock(moment))}{moment !== at ? t("（最接近搜索内容的片段）") : ""}
        </p>
      )}
    </div>
  );
}
