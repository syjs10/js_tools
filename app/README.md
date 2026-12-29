# JSTools 应用

本目录包含 Vue 前端与 `src-tauri` Rust 桌面入口。完整的功能、运行方式和转换约定见 [项目说明](../README.md)。

```sh
pnpm install
pnpm tauri dev
```

常用命令：

- `pnpm dev`：浏览器预览。
- `pnpm test`：转换逻辑测试（Node.js 22.18+）。
- `pnpm build`：TypeScript 检查与前端构建。
- `pnpm tauri build`：桌面应用打包。
