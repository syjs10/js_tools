import { textStats } from './text-stats.ts';
const worker = globalThis as unknown as {
  onmessage: ((event: MessageEvent<{ id: number; text: string }>) => void) | null;
  postMessage(message: unknown): void;
};
worker.onmessage = ({ data }) => {
  try { worker.postMessage({ id: data.id, result: textStats(data.text) }); }
  catch (cause) { worker.postMessage({ id: data.id, error: cause instanceof Error ? cause.message : String(cause) }); }
};
