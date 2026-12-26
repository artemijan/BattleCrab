import { useEffect, useRef, useState } from "react";

import modelUrl from "../../assets/battle-crab.glb";
import posterNarrow from "../../assets/battle-crab-narrow.webp";
import poster from "../../assets/battle-crab.webp";
import oval from "../../assets/oval-mask.webp";
import room from "../../assets/server-room.webp";
import { cx } from "./ui";

/**
 * The 3D scene on the landing page: the Battle Crab, idle with its glowing +16
 * sword, on the platform of the server room picture. The view rises
 * over it as the page scrolls down, and dragging turns the crab.
 *
 * The still picture is what paints first, and what stays when WebGL is missing
 * or the model does not load. three.js is imported on demand so no other page
 * pays for it (build.ts has `splitting` on for this).
 *
 * src/lib/battle-crab.ts, src/lib/glow-data.ts and the model are written by the
 * game client's tools/custom_npc_web.py.
 */
export function BattleCrab({ className }: { className?: string }) {
  const box = useRef<HTMLDivElement>(null);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    let crab: { dispose(): void } | undefined;
    let gone = false;
    const failed = (error: unknown) => console.warn("Battle Crab stays a picture:", error);

    import("../lib/battle-crab")
      .then(({ createBattleCrab }) => {
        if (gone || !box.current) return;
        crab = createBattleCrab(box.current, {
          url: modelUrl,
          room,
          onReady: () => setReady(true),
          onError: failed,
        });
      })
      .catch(failed);

    return () => {
      gone = true;
      crab?.dispose();
      setReady(false);
    };
  }, []);

  return (
    <div
      className={cx("relative aspect-3/2 sm:aspect-video", className)}
      // an oval that fades into the page, whatever the theme
      style={{ maskImage: `url(${oval})`, maskSize: "100% 100%" }}
    >
      <picture>
        <source media="(min-width: 640px)" srcSet={poster} width={1344} height={756} />
        <img
          src={posterNarrow}
          width={1134}
          height={756}
          alt="BattleCrab: a crab warrior with a glowing sword and a shield in a server room"
          loading="eager"
          fetchPriority="high"
          className={cx("absolute inset-0 size-full object-cover", ready && "invisible")}
        />
      </picture>
      <div ref={box} className={cx("absolute inset-0", !ready && "invisible")} />
    </div>
  );
}
