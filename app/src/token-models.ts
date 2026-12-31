import type { TokenEncoding } from './token-counter.ts';

export const localTokenizerIds = ['qwen25', 'qwen3', 'deepseek-v3', 'deepseek-r1', 'deepseek-v4', 'glm', 'llama', 'hunyuan', 'mistral', 'kimi'] as const;
export type LocalTokenizerId = typeof localTokenizerIds[number];
export type ModelTokenizer = TokenEncoding | LocalTokenizerId;
export interface TokenModel { id: string; label: string; provider: string; tokenizer: ModelTokenizer; accuracy: 'exact' | 'estimate'; source: string; note?: string }
const openaiSource = 'https://github.com/openai/tiktoken/blob/main/tiktoken/model.py';
const hf = (repo: string) => 'https://huggingface.co/' + repo;
const exact = (provider: string, tokenizer: ModelTokenizer, source: string, labels: string[]): TokenModel[] => labels.map(label => ({ id: label, label, provider, tokenizer, accuracy: 'exact', source }));
const estimate = (provider: string, tokenizer: ModelTokenizer, source: string, labels: string[], note: string): TokenModel[] => labels.map(label => ({ id: label, label: label + ' · 估算', provider, tokenizer, accuracy: 'estimate', source, note }));
export const tokenModels: TokenModel[] = [
  ...exact('OpenAI', 'o200k_base', openaiSource, ['GPT-5', 'GPT-5 mini', 'GPT-5 nano', 'GPT-5.1', 'GPT-5.2', 'GPT-4.1', 'GPT-4.1 mini', 'GPT-4.1 nano', 'GPT-4o', 'GPT-4o mini', 'GPT-4.5', 'o1', 'o3', 'o3 mini', 'o4 mini']),
  ...exact('OpenAI', 'cl100k_base', openaiSource, ['GPT-4', 'GPT-4 Turbo', 'GPT-3.5 Turbo', 'text-embedding-3-small', 'text-embedding-3-large', 'text-embedding-ada-002']),
  ...exact('通义千问 Qwen', 'qwen25', hf('Qwen/Qwen2.5-7B-Instruct'), ['Qwen2.5']),
  ...exact('通义千问 Qwen', 'qwen3', hf('Qwen/Qwen3-8B'), ['Qwen3']),
  ...estimate('通义千问 Qwen', 'qwen3', 'https://help.aliyun.com/zh/model-studio/models', ['qwen-plus', 'qwen-turbo', 'qwen-max'], '按公开 Qwen3 词表估算；商业 API 的模型版本和分词规则可能不同。'),
  ...exact('DeepSeek', 'deepseek-v3', hf('deepseek-ai/DeepSeek-V3'), ['DeepSeek-V3']),
  ...exact('DeepSeek', 'deepseek-v4', 'https://api-docs.deepseek.com/quick_start/token_usage', ['DeepSeek-V4']),
  ...exact('DeepSeek', 'deepseek-r1', hf('deepseek-ai/DeepSeek-R1'), ['DeepSeek-R1']),
  ...estimate('DeepSeek', 'deepseek-v4', 'https://api-docs.deepseek.com/quick_start/token_usage', ['deepseek-chat', 'deepseek-reasoner'], '按当前官方 API 文档提供的 V4 词表估算；API 别名可能随版本更新。'),
  ...exact('智谱 GLM', 'glm', hf('zai-org/GLM-4.5'), ['GLM-4.5']),
  ...estimate('智谱 GLM', 'glm', 'https://docs.bigmodel.cn/', ['GLM-4', 'GLM-4 Flash', 'GLM-4.6', 'GLM-4.7'], '以 GLM-4.5 公开词表估算，其他版本的 API 用量可能不同。'),
  ...exact('腾讯混元', 'hunyuan', hf('tencent/Hunyuan-7B-Instruct'), ['Hunyuan-7B-Instruct']),
  ...estimate('腾讯混元', 'hunyuan', 'https://cloud.tencent.com/document/product/1729', ['hunyuan-turbo', 'hunyuan-lite'], '按公开 Hunyuan-7B 词表估算，商业 API 未公开相同分词规则。'),
  ...exact('Moonshot / Kimi', 'kimi', hf('moonshotai/Kimi-K2-Instruct'), ['Kimi-K2-Instruct']),
  ...estimate('Moonshot / Kimi', 'kimi', 'https://platform.moonshot.cn/docs', ['kimi-k2', 'moonshot-v1'], '使用公开 Kimi-K2 词表作参考；API 版本请以官方 token 计数接口为准。'),
  ...estimate('字节豆包', 'o200k_base', 'https://www.volcengine.com/docs/82379', ['Doubao Seed', 'Doubao Seed 1.6', 'Doubao Pro', 'Doubao Lite'], '未公开完整对应词表；使用 o200k_base 参考估算，不能作为豆包的精确用量。'),
  ...estimate('百度文心', 'o200k_base', 'https://cloud.baidu.com/doc/WENXINWORKSHOP/index.html', ['ERNIE 4.5', 'ERNIE Speed', 'ERNIE Lite'], '未核对对应商业模型的完整词表；使用 o200k_base 参考估算。'),
  ...exact('Meta Llama', 'llama', hf('Xenova/Meta-Llama-3.1-Tokenizer'), ['Llama 3.1']),
  ...estimate('Meta Llama', 'llama', hf('meta-llama'), ['Llama 3', 'Llama 3.2', 'Llama 3.3'], '采用 Llama 3.1 词表作参考；其他发布版本未逐一核对。'),
  ...exact('Mistral', 'mistral', hf('mistralai/Mistral-7B-Instruct-v0.3'), ['Mistral-7B v0.3']),
  ...estimate('Mistral', 'mistral', 'https://docs.mistral.ai/guides/tokenization', ['Mistral Large', 'Mistral Small', 'Codestral'], '以 Mistral-7B v0.3 词表估算，商业模型可能使用不同版本的 Tekken/SentencePiece。'),
  ...estimate('Anthropic Claude', 'cl100k_base', 'https://platform.claude.com/docs/en/build-with-claude/token-counting', ['Claude Sonnet', 'Claude Opus', 'Claude Haiku', 'Claude 3.5 Sonnet', 'Claude 3.7 Sonnet', 'Claude Sonnet 4', 'Claude Sonnet 4.5', 'Claude Opus 4', 'Claude Opus 4.5', 'Claude Haiku 4.5'], 'Claude 未提供这些模型的完整本地词表；cl100k_base 仅供参考，精确统计需官方 count_tokens 接口。'),
  ...estimate('Google Gemini', 'o200k_base', 'https://ai.google.dev/gemini-api/docs/tokens', ['Gemini Pro', 'Gemini Flash', 'Gemini Flash Lite', 'Gemini 2.5 Pro', 'Gemini 2.5 Flash', 'Gemini 2.5 Flash Lite', 'Gemini 3 Pro'], 'Gemini 使用自己的 tokenizer；o200k_base 仅供参考，精确统计需官方 countTokens 接口。'),
  ...exact('直接选择编码', 'o200k_base', openaiSource, ['o200k_base']),
  ...exact('直接选择编码', 'cl100k_base', openaiSource, ['cl100k_base']),
];
export const tokenModelGroups = [...new Set(tokenModels.map(model => model.provider))].map(provider => ({ provider, models: tokenModels.filter(model => model.provider === provider) }));
export function getTokenModel(id: unknown): TokenModel { return tokenModels.find(model => model.id === id) ?? tokenModels[0]!; }
export function restoreTokenModel(initial: Record<string, unknown>): TokenModel { return getTokenModel(initial.model ?? initial.encoding); }
export interface TokenizerData { tokenizer: Record<string, any>; config: Record<string, unknown> }
const assets = {
  qwen25: () => import('./tokenizers/qwen25.json?url'), qwen3: () => import('./tokenizers/qwen3.json?url'),
  'deepseek-v3': () => import('./tokenizers/deepseek-v3.json?url'), 'deepseek-r1': () => import('./tokenizers/deepseek-r1.json?url'), 'deepseek-v4': () => import('./tokenizers/deepseek-v4.json?url'),
  glm: () => import('./tokenizers/glm.json?url'), llama: () => import('./tokenizers/llama.json?url'),
  hunyuan: () => import('./tokenizers/hunyuan.json?url'), mistral: () => import('./tokenizers/mistral.json?url'), kimi: () => import('./tokenizers/kimi.json?url'),
};
const dataCache = new Map<LocalTokenizerId, Promise<TokenizerData>>();
/** Only packaged app assets are fetched. User text never leaves the local worker. */
export function loadModelTokenizer(id: LocalTokenizerId): Promise<TokenizerData> {
  let pending = dataCache.get(id);
  if (!pending) {
    pending = assets[id]().then(async asset => {
      const response = await fetch(asset.default);
      if (!response.ok) throw new Error('无法加载本地模型词表。');
      return { tokenizer: await response.json(), config: { clean_up_tokenization_spaces: false } };
    });
    if (dataCache.size >= 2) dataCache.delete(dataCache.keys().next().value!);
    dataCache.set(id, pending); void pending.catch(() => dataCache.delete(id));
  }
  return pending;
}
