# Backuper

<p align="center">
  <strong>Портативные резервные копии для Windows</strong><br/>
  Фоновое приложение в трее: задания, расписание, ротация версий.
</p>

<p align="center">
  <a href="https://github.com/d-shorkin/backuper/releases">Скачать</a> ·
  <a href="https://github.com/d-shorkin/backuper/wiki">Документация (Wiki)</a> ·
  <a href="https://github.com/d-shorkin/backuper/actions">CI</a>
</p>

---

## Зачем

Backuper держит несколько простых заданий бэкапа и спокойно работает в фоне.  
Окно можно закрыть — процесс останется в системном трее и продолжит жить по расписанию.

Один источник → одно задание. Полный бэкап в папку или ZIP. Несколько версий с ротацией.

---

## Как выглядит

### Список заданий

![Список заданий](docs/screenshots/jobs.png)

### Настройка задания

![Форма задания](docs/screenshots/job-form.png)

---

## Возможности

| | |
|---|---|
| **Задания** | Несколько независимых заданий, в каждом один файл или папка |
| **Форматы** | Копия «как есть» или ZIP со степенью сжатия |
| **Расписание** | Ежедневно / еженедельно / ежемесячно / интервал / расширенный режим |
| **Ротация** | По возрасту и/или числу версий |
| **После бэкапа** | Опционально удалить источник |
| **Трей** | Закрытие окна = в трей; автозапуск Windows; тосты |
| **Portable** | exe + папка `data/` рядом — без обязательного установщика |

> Восстановление из бэкапа в текущей версии не входит — только создание копий.

---

## Быстрый старт

1. Скачайте portable-сборку из [Releases](https://github.com/d-shorkin/backuper/releases).
2. Положите exe в любую папку.
3. Запустите — рядом появится `data/` (конфиг, история, логи).
4. Добавьте задание и при желании включите расписание.

Сборка из исходников и детали — в [Wiki](https://github.com/d-shorkin/backuper/wiki).

---

## Документация

Техническая информация вынесена в **Wiki** (исходники страниц также в `docs/wiki/`):

- [Сборка и разработка](https://github.com/d-shorkin/backuper/wiki/Building)
- [Portable и данные](https://github.com/d-shorkin/backuper/wiki/Portable)
- [Расписание](https://github.com/d-shorkin/backuper/wiki/Schedule)
- [Модель задания](https://github.com/d-shorkin/backuper/wiki/Job-model)
- [Трей, автозапуск, CI](https://github.com/d-shorkin/backuper/wiki/Tray-CI)
- [Ограничения MVP](https://github.com/d-shorkin/backuper/wiki/Limitations)

Как впервые залить Wiki: см. [`docs/wiki/README.md`](docs/wiki/README.md).

---

## Лицензия

[MIT](LICENSE) © Dmitriy Shorkin
