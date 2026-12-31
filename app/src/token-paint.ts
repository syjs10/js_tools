import type { TokenFragment } from './token-counter.ts';
/** Count whole input first; only paint work is batched so BPE boundaries stay exact. */
export function paintTokenFragments(fragments: readonly TokenFragment[], append: (batch: readonly TokenFragment[]) => void, progress: (done: number) => void, schedule = (callback: () => void) => requestAnimationFrame(callback), unschedule = (id: number) => cancelAnimationFrame(id)): () => void {
  let index = 0; let stopped = false; let frame = 0;
  const step = () => {
    if (stopped) return;
    const end = Math.min(index + 500, fragments.length);
    append(fragments.slice(index, end)); index = end; progress(index);
    if (!stopped && index < fragments.length) frame = schedule(step);
  };
  frame = schedule(step);
  return () => { stopped = true; unschedule(frame); };
}
