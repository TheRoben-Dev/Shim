<script lang="ts">
  import { pictureOf } from "../shapes";

  let { name, cut = false }: { name: string; cut?: boolean } = $props();
  const p = $derived(pictureOf(name));
</script>

<svg viewBox={p.viewBox} class:cut aria-hidden="true">
  {#each p.faces as f, i (i)}<path d={f.d} class="t{f.tone}" />{/each}
</svg>

<style>
  svg {
    --c: var(--part);
    display: block;
    width: 100%;
    height: 100%;
    stroke-linejoin: round;
    stroke-linecap: round;
    stroke-width: 1;
  }
  .cut {
    --c: var(--cut);
  }
  .t0 {
    fill: color-mix(in srgb, var(--c) 62%, white);
    stroke: color-mix(in srgb, var(--c) 62%, white);
  }
  .t1 {
    fill: var(--c);
    stroke: var(--c);
  }
  .t2 {
    fill: color-mix(in srgb, var(--c) 82%, #7a3c00);
    stroke: color-mix(in srgb, var(--c) 82%, #7a3c00);
  }
  .t3 {
    fill: color-mix(in srgb, var(--c) 52%, #6b3a00);
  }
  .t4 {
    fill: none;
    stroke: var(--cut);
    stroke-width: 1.6;
    stroke-dasharray: 3 3;
  }
</style>
