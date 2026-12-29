import { runRegex, type RegexRequest } from './regex-model.ts';
import { Tiktoken, type TiktokenBPE } from 'js-tiktoken/lite';
import { assertTokenInput, countTokensWithEncoder, createTokenEncoder, type LocalTokenEncoder, type TokenEncoding } from './token-counter.ts';

type WorkerRequest = { id: number; request: RegexRequest } | { id: number; task: 'token'; text: string; encoding: TokenEncoding; ranks?: TiktokenBPE };
const tokenEncoders = new Map<TokenEncoding, LocalTokenEncoder>();

// A local structural type avoids importing WebWorker lib alongside the app's DOM lib.
const worker = globalThis as unknown as {
  onmessage: ((event: MessageEvent<WorkerRequest>) => void) | null;
  postMessage(message: unknown): void;
};
worker.onmessage = event => {
  const message = event.data;
  if ('task' in message && message.task === 'token') {
    try {
      assertTokenInput(message.text, message.encoding);
      let encoder = tokenEncoders.get(message.encoding);
      if (!encoder) {
        if (!message.ranks) throw new Error('缺少本地 Token 编码表。');
        encoder = createTokenEncoder(new Tiktoken(message.ranks), message.ranks);
        tokenEncoders.set(message.encoding, encoder);
      }
      worker.postMessage({ id: message.id, result: countTokensWithEncoder(message.text, message.encoding, encoder) });
    }
    catch (cause) { worker.postMessage({ id: message.id, error: cause instanceof Error ? cause.message : String(cause) }); }
  } else if ('request' in message) {
    worker.postMessage({ id: message.id, result: runRegex(message.request) });
  }
};
