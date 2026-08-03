# Сборка и разработка

## Требования

- Windows 10/11
- [Node.js](https://nodejs.org/) 18+
- [Rust](https://rustup.rs/) (stable)
- WebView2 (обычно уже есть в Windows 10/11)

## Разработка

```bash
npm install
npm run tauri dev
```

## Portable-сборка

Без установщика — один exe:

```bash
npm run build:portable
```

Готовый файл: `src-tauri/target/release/backuper.exe`.

## NSIS-установщик

```bash
npm run tauri build
```

Артефакты: `src-tauri/target/release/bundle/nsis/`.

## Структура проекта

```
src/                 — UI (Vite + vanilla JS)
src-tauri/src/
  lib.rs             — трей, плагины, точка входа
  models.rs          — Job, Schedule, History
  storage.rs         — JSON в data/
  schedule.rs        — next run / match
  backup.rs          — copy/zip + retention
  commands.rs        — Tauri-команды
  scheduler.rs       — фоновый тикер
  logger.rs          — data/logs/app.log
```
