<script module lang="ts">
  /** Round-ended line icons on a 20 px grid. */
  const PATHS = {
    undo: "M7.5 4 4 7.5 7.5 11M4.5 7.5H12a4.2 4.2 0 0 1 0 8.5H8",
    redo: "M12.5 4 16 7.5 12.5 11M15.5 7.5H8A4.2 4.2 0 0 0 8 16h4",
    save: "M10 3.5v9M6.5 9l3.5 3.5L13.5 9M4 16.5h12",
    share: "M10 12.5v-9M6.5 7 10 3.5 13.5 7M4 11v3.5a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V11",
    gear: "M4 6h6M14 6h2M4 14h2M10 14h6M12 4.2v3.6M8 12.2v3.6",
    back: "M11.5 4.5 6 10l5.5 5.5",
    down: "M5.5 8l4.5 4.5L14.5 8",
    up: "M5.5 12 10 7.5l4.5 4.5",
    eye: "M2.5 10S5.2 5 10 5s7.5 5 7.5 5-2.7 5-7.5 5-7.5-5-7.5-5ZM10 7.9a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2Z",
    hidden: "M3 8.5s2.5 4 7 4 7-4 7-4M10 12.5V15M5.6 11.2 4.2 13.3M14.4 11.2l1.4 2.1",
    trash: "M4 6h12M8 6V4h4v2M5.5 6l.7 9a1.5 1.5 0 0 0 1.5 1.4h4.6a1.5 1.5 0 0 0 1.5-1.4l.7-9",
    fit: "M4 7.5V5.5A1.5 1.5 0 0 1 5.5 4h2M12.5 4h2A1.5 1.5 0 0 1 16 5.5v2M16 12.5v2a1.5 1.5 0 0 1-1.5 1.5h-2M7.5 16h-2A1.5 1.5 0 0 1 4 14.5v-2",
    check: "M4.5 10.5 8.5 14.5 15.5 6",
    warn: "M10 5.5v5.5M10 14.4v.1",
    cross: "M6 6l8 8M14 6l-8 8",
    info: "M10 9.5v5M10 5.9v.1",
    move: "M10 3v14M3 10h14M8 5l2-2 2 2M8 15l2 2 2-2M5 8l-2 2 2 2M15 8l2 2-2 2",
    rotate: "M16 10a6 6 0 1 1-1.9-4.4M15 2.5v3.7h-3.7",
    scale: "M3.5 11v5.5H9M3.5 16.5 9.5 10.5M9 3.5h7.5V11H9z",
    extrude: "M3.5 12.5v4h13v-4M10 12.5v-9M7 6.5l3-3 3 3",
    inset: "M4.5 3.5h11a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1v-11a1 1 0 0 1 1-1ZM7.5 7.5h5v5h-5z",
    bevel: "M3.5 16.5V10A6.5 6.5 0 0 1 10 3.5h6.5v13z",
    cut: "M3.5 5h13v10h-13zM10 2.5v15",
    subtract: "M12.5 7.5v-3a1 1 0 0 0-1-1h-7a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1h3v-5zM11 16.5h.6M14.7 16.5h.8a1 1 0 0 0 1-1v-.8M16.5 11.6v-.6",
    copy: "M12.5 7.5v-3a1 1 0 0 0-1-1h-7a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1h3M8.5 7.5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1Z",
    merge: "M3.5 3.5h9v4h4v9h-9v-4h-4z",
  } as const;
  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name, size = 20 }: { name: IconName; size?: number } = $props();
</script>

<svg viewBox="0 0 20 20" width={size} height={size} aria-hidden="true"><path d={PATHS[name]} /></svg>

<style>
  svg {
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
