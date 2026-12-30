import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { ProgressEvent } from "./types";

const THROTTLE_MS = 200;

export function useProgressEvent(op: string, active: boolean): ProgressEvent | null {
  const [event, setEvent] = useState<ProgressEvent | null>(null);
  const lastEmitRef = useRef(0);
  const pendingRef = useRef<ProgressEvent | null>(null);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    if (!active) {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
      pendingRef.current = null;
      lastEmitRef.current = 0;
      setEvent(null);
      return;
    }
    if (!api.isTauri) {
      return;
    }
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    const flush = (payload: ProgressEvent) => {
      if (cancelled) return;
      lastEmitRef.current = Date.now();
      pendingRef.current = null;
      setEvent(payload);
    };

    listen<ProgressEvent>("ws://progress", (msg) => {
      if (cancelled || msg.payload.op !== op) return;
      const now = Date.now();
      const elapsed = now - lastEmitRef.current;
      if (elapsed >= THROTTLE_MS) {
        flush(msg.payload);
      } else {
        pendingRef.current = msg.payload;
        if (timerRef.current === null) {
          timerRef.current = window.setTimeout(() => {
            timerRef.current = null;
            if (pendingRef.current) flush(pendingRef.current);
          }, THROTTLE_MS - elapsed);
        }
      }
    })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // Ignore listener registration errors in restricted webviews
      });

    return () => {
      cancelled = true;
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
      unlisten?.();
    };
  }, [op, active]);

  return event;
}
