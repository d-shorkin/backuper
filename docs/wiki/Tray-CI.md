# Трей, автозапуск, CI

## Трей и автозапуск

- Закрытие окна **не завершает** процесс — приложение остаётся в трее.
- Меню трея: **Открыть**, **Запустить все включённые**, **Выход**.
- Автозапуск — вкладка «Настройки» (автозагрузка Windows).
- При автозапуске стартует со флагом `--minimized` (сразу в трее).

## CI/CD (GitHub Actions)

| Workflow | Файл | Когда | Что делает |
|----------|------|--------|------------|
| **CI** | `.github/workflows/ci.yml` | push/PR в `main` | portable-сборка, артефакт exe |
| **Release** | `.github/workflows/release.yml` | тег `v*` | portable + NSIS, **draft** Release |

Версии в `package.json` и `src-tauri/tauri.conf.json` должны совпадать с тегом (`v0.1.0` → `0.1.0`):

```bash
git tag v0.1.0
git push origin v0.1.0
```

Затем откройте draft Release на GitHub и опубликуйте вручную.
