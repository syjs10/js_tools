import type { Text } from "@codemirror/state";
import type { Chunk } from "@codemirror/merge";

export interface DiffStats {
  chunks: number;
  added: number;
  removed: number;
  precise: boolean;
}

function changedLines(document: Text, from: number, to: number): string[] {
  if (from === to || document.length === 0) return [];
  const start = document.lineAt(Math.min(from, document.length)).number;
  const end = document.lineAt(Math.min(to - 1, document.length)).number;
  return Array.from({ length: end - start + 1 }, (_, index) => document.line(start + index).text);
}

export function diffStats(chunks: readonly Chunk[], left: Text, right: Text): DiffStats {
  let added = 0;
  let removed = 0;
  for (const chunk of chunks) {
    const a = changedLines(left, chunk.fromA, chunk.toA);
    const b = changedLines(right, chunk.fromB, chunk.toB);
    let start = 0;
    let endA = a.length;
    let endB = b.length;
    // 行对齐块可能包含插入点旁的相同行；统计时去掉这些上下文。
    while (start < endA && start < endB && a[start] === b[start]) start += 1;
    while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA -= 1; endB -= 1; }
    added += endB - start;
    removed += endA - start;
  }
  return {
    chunks: chunks.length,
    added,
    removed,
    precise: chunks.every((chunk) => chunk.precise),
  };
}
