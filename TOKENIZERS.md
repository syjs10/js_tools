# Token 模型与词表

Token 工具的下拉菜单按厂商分组，选择模型后自动重新计算。纯文本、Token ID、字节明细和完整彩色分段均在本机处理，无需 API Key。词表是安装包内的静态资源，首次选中时加载，不会下载模型权重或上传输入内容。

## 已核对的本地编码

| 模型 | 本地词表 / 编码 | 来源 |
| --- | --- | --- |
| GPT-5 / 5.1 / 5.2、GPT-4.1、GPT-4o、GPT-4.5、o1 / o3 / o4 mini | o200k_base | [OpenAI tiktoken 映射](https://github.com/openai/tiktoken/blob/main/tiktoken/model.py) |
| GPT-4、GPT-4 Turbo、GPT-3.5 Turbo、Embedding 3 / ada-002 | cl100k_base | [OpenAI tiktoken 映射](https://github.com/openai/tiktoken/blob/main/tiktoken/model.py) |
| Qwen2.5 | Qwen2.5-7B-Instruct tokenizer.json | [Qwen 官方模型](https://huggingface.co/Qwen/Qwen2.5-7B-Instruct) |
| Qwen3 | Qwen3-8B tokenizer.json | [Qwen 官方模型](https://huggingface.co/Qwen/Qwen3-8B) |
| DeepSeek-V3 / R1 | 分别保存 V3 和 R1 的 tokenizer.json | [V3](https://huggingface.co/deepseek-ai/DeepSeek-V3) / [R1](https://huggingface.co/deepseek-ai/DeepSeek-R1) |
| DeepSeek-V4 | API 文档提供的 tokenizer.json | [官方 Token 用量文档](https://api-docs.deepseek.com/quick_start/token_usage) |
| GLM-4.5 | GLM-4.5 tokenizer.json | [智谱官方模型](https://huggingface.co/zai-org/GLM-4.5) |
| Hunyuan-7B-Instruct | Hunyuan-7B-Instruct tokenizer.json | [腾讯官方模型](https://huggingface.co/tencent/Hunyuan-7B-Instruct) |
| Kimi-K2-Instruct | tiktoken.model 与 tokenization_kimi.py 的分词表达式 | [Moonshot 官方模型](https://huggingface.co/moonshotai/Kimi-K2-Instruct) |
| Llama 3.1 | Meta-Llama-3.1-Tokenizer tokenizer.json | [公开词表镜像](https://huggingface.co/Xenova/Meta-Llama-3.1-Tokenizer) |
| Mistral-7B v0.3 | Mistral-7B-Instruct-v0.3 tokenizer.json | [Mistral 官方模型](https://huggingface.co/mistralai/Mistral-7B-Instruct-v0.3) |

Qwen 的词表执行 NFC Unicode 规范化。着色仍然显示完整原始输入，跨规范化字符的 Token 合并成一个色块；字节明细对应规范化后实际编码的数据。Mistral 的起始 Metaspace 计入 Token 数，但合成空格不算输入字节。OpenAI 和 Kimi 的特殊 Token 字面量按普通文本处理；其他本地模型遵循各自 tokenizer.json 的特殊 Token 识别规则。所有模型都关闭截断、补齐和自动添加 BOS/EOS。

V3 与 R1 的基础 BPE 相同，但附加 Token 不完全一致，因此使用各自完整词表。Qwen2.5 和 Qwen3 也分别保存词表，便于之后升级。

## 标注为“估算”的模型

Claude、Gemini、豆包、文心等商业模型，以及未单独核对的 Qwen / GLM / Kimi / 混元 / Mistral / Llama API 版本，仍可以选择并计算参考值。菜单、结果提示和状态栏均明确显示“估算”，同时说明采用的参考词表；不会把第三方编码声称为这些模型的专属编码。工具栏的“词表来源”可直接打开对应资料。

Claude 的精确计数应使用官方 [count_tokens](https://platform.claude.com/docs/en/build-with-claude/token-counting)；Gemini 使用官方 [countTokens](https://ai.google.dev/gemini-api/docs/tokens)。当前工具不调用这些远程接口。API 别名可能随服务商更新，公开开源模型的词表也不能保证和同厂商商业 API 完全一致。

结果只统计输入的纯文本，不计聊天模板、角色、工具定义、图片、推理输出或计费规则。

## 完整分批着色

先在独立 Worker 中对完整文本分词，再按每帧最多 500 个分段逐步添加颜色。编码前不人为切块，以免改变跨块 BPE 合并和 Token 数。CodeMirror 只渲染可见区域的 DOM；全部分段均有颜色范围，滚动到末尾仍会显示颜色。进度显示已着色 / 总分段，输入和模型变化会取消旧任务；可以手动取消统计。输入长度及着色段数没有人为上限，实际处理能力取决于设备内存和词表算法。

独立窗口保留所选模型，兼容旧版本仅保存 encoding 的窗口状态。

## 校验与资源说明

本次核对日期：2026-12-29。10 套新增本地词表共 170 组样本，逐项比对官方 Python tokenizers 0.22.2 / tiktoken 0.14.0 的 Token ID，覆盖中文、英文、阿拉伯文、Emoji、组合字符、特殊 Token 字符串、JSON、代码、空文本和长文本。短样本保存在 app/tests/fixtures/token-reference.json，前端测试直接读取真实词表验证；长文本另有完整着色、取消任务和 Worker 缓存测试。

资源位于 app/src/tokenizers。JSON 仅移除格式空白并关闭 padding/truncation；Kimi 的原始排名表转换为 js-tiktoken 所需的排名格式，Unicode 集合交集改写为等价的 JavaScript 表达式。来源、SHA-256 和处理方式保存在 manifest.json，许可文件随源码及应用保留。词表按需加载，主线程数据缓存与 Worker 编码器缓存各保留最多两套。
