# Как опубликовать Wiki на GitHub

Исходники страниц: `docs/wiki/` в этом репозитории.  
На GitHub Wiki — отдельный git-репозиторий: `d-shorkin/backuper.wiki.git`.

## Один раз

1. Откройте https://github.com/d-shorkin/backuper/wiki  
2. Если Wiki пустая — нажмите **Create the first page**, сохраните (так создаётся wiki-репозиторий).  
3. Settings → Features → **Wikis** должно быть включено.

## Загрузка страниц

```bash
git clone git@github.com:d-shorkin/backuper.wiki.git
cd backuper.wiki
cp -r ../backuper/docs/wiki/* .
# не копируйте этот README.md как страницу Wiki, либо переименуйте
rm -f README.md
git add .
git commit -m "Docs: initial wiki pages"
git push origin master
```

На Wiki ветка обычно `master`.

Ссылки `[[Building|Сборка и разработка]]` — внутренние ссылки GitHub Wiki.
