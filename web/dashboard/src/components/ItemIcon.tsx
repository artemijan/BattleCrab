import { useQuery } from "@tanstack/react-query";

import atlasUrl from "../../assets/l2icons.webp";
import mapAsset from "../../assets/l2icons.json" with { type: "file" };
import { cx } from "./ui";

// The import is a URL, but tsc types it as the file's contents. Dropping the
// attribute would inline the whole map into the bundle.
const mapUrl = mapAsset as unknown as string;

type IconMap = {
  cell: number;
  columns: number;
  icons: Record<string, number>;
};

function useIconMap(): IconMap | undefined {
  const { data } = useQuery({
    queryKey: ["l2icons"],
    queryFn: async (): Promise<IconMap> => {
      const response = await fetch(mapUrl);
      if (!response.ok) throw new Error(`icon map: HTTP ${response.status}`);
      return response.json();
    },
    staleTime: Infinity,
    gcTime: Infinity,
  });
  return data;
}

export function ItemIcon({
  icon,
  className,
  bare = false,
}: {
  icon: string | null;
  className?: string;
  bare?: boolean;
}) {
  const map = useIconMap();
  const index = icon !== null ? map?.icons[icon] : undefined;

  return (
    <span
      aria-hidden
      className={cx(
        "block size-8 shrink-0",
        !bare && "rounded-md border border-(--surface-border) bg-black/30",
        className,
      )}
      style={
        index !== undefined && map
          ? {
              backgroundImage: `url(${atlasUrl})`,
              backgroundPosition: `-${(index % map.columns) * map.cell}px -${
                Math.floor(index / map.columns) * map.cell
              }px`,
            }
          : undefined
      }
    />
  );
}
