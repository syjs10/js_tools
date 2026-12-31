import { Tiktoken, type TiktokenBPE } from 'js-tiktoken/lite';
import { countTokensWithEncoder, createTokenEncoder, tokenEncodings, type LocalTokenEncoder, type TokenEncoding } from './token-counter.ts';
import { createModelEncoder, countTokensWithModel, type ModelEncoder } from './model-token-counter.ts';
import type { LocalTokenizerId, ModelTokenizer, TokenizerData } from './token-models.ts';
const encoders = new Map<ModelTokenizer, LocalTokenEncoder | ModelEncoder>();
const worker = globalThis as unknown as { onmessage: ((event: MessageEvent<{ id: number; text: string; encoding: ModelTokenizer; ranks?: TiktokenBPE; data?: TokenizerData }>) => void) | null; postMessage(message: unknown): void };
worker.onmessage = event => {
  const message = event.data;
  try {
    let encoder = encoders.get(message.encoding);
    const isTiktoken = tokenEncodings.includes(message.encoding as TokenEncoding);
    if (!encoder) {
      if (isTiktoken) { if (!message.ranks) throw new Error('缺少本地 Token 编码表。'); encoder = createTokenEncoder(new Tiktoken(message.ranks), message.ranks); }
      else { if (!message.data) throw new Error('缺少本地模型词表。'); encoder = createModelEncoder(message.encoding as LocalTokenizerId, message.data); }
      if (encoders.size >= 2) encoders.delete(encoders.keys().next().value!);
      encoders.set(message.encoding, encoder);
    }
    const result = isTiktoken ? countTokensWithEncoder(message.text, message.encoding as TokenEncoding, encoder as LocalTokenEncoder) : countTokensWithModel(message.text, encoder as ModelEncoder);
    worker.postMessage({ id: message.id, result });
  } catch (cause) { worker.postMessage({ id: message.id, error: cause instanceof Error ? cause.message : String(cause) }); }
};
