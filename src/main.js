const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { open } = window.__TAURI__.dialog;

const WEEKDAY_NAMES = {
  1: "пн",
  2: "вт",
  3: "ср",
  4: "чт",
  5: "пт",
  6: "сб",
  7: "вс",
};

let currentMode = "daily";
let editingLastTriggered = null;

function $(id) {
  return document.getElementById(id);
}

function setStatus(text) {
  $("status-line").textContent = text;
}

function setupTabs() {
  const tabs = document.querySelectorAll(".tab");
  const panels = {
    jobs: $("panel-jobs"),
    history: $("panel-history"),
    settings: $("panel-settings"),
  };

  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      const id = tab.dataset.tab;
      tabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle("is-active", active);
        t.setAttribute("aria-selected", active ? "true" : "false");
      });
      Object.entries(panels).forEach(([key, panel]) => {
        const active = key === id;
        panel.classList.toggle("is-active", active);
        panel.hidden = !active;
      });
      if (id === "history") refreshHistory();
      if (id === "settings") refreshSettings();
    });
  });
}

function parseTime(value, fallback = { hour: 10, minute: 0 }) {
  if (!value || !value.includes(":")) return fallback;
  const [h, m] = value.split(":").map((x) => Number(x));
  if (Number.isNaN(h) || Number.isNaN(m)) return fallback;
  return { hour: h, minute: m };
}

function formatTime(hour, minute) {
  return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
}

function formatNextRun(iso) {
  if (!iso) return "—";
  const [date, time] = iso.split("T");
  return `${date} ${time?.slice(0, 5) ?? ""}`;
}

function describeSchedule(schedule) {
  if (!schedule) return "вручную";
  switch (schedule.mode) {
    case "daily":
      return `ежедневно в ${formatTime(schedule.hour, schedule.minute)}`;
    case "weekly": {
      const days = (schedule.weekdays || [])
        .map((d) => WEEKDAY_NAMES[d] || d)
        .join(", ");
      return `еженедельно (${days || "—"}) в ${formatTime(schedule.hour, schedule.minute)}`;
    }
    case "monthly": {
      const day =
        schedule.dayOfMonth === "last" || schedule.dayOfMonth?.toLowerCase?.() === "last"
          ? "последний день"
          : `день ${schedule.dayOfMonth}`;
      return `ежемесячно, ${day}, ${formatTime(schedule.hour, schedule.minute)}`;
    }
    case "interval":
      return `каждые ${schedule.every} ${
        schedule.unit === "hours" ? "ч" : "мин"
      }`;
    case "advanced":
      return `расширенное · ${formatTime(schedule.hour, schedule.minute)}`;
    default:
      return "расписание";
  }
}

function fillMonthlyDaySelect() {
  const sel = $("sch-monthly-day");
  sel.innerHTML = "";
  for (let i = 1; i <= 31; i++) {
    const opt = document.createElement("option");
    opt.value = String(i);
    opt.textContent = String(i);
    sel.appendChild(opt);
  }
  const last = document.createElement("option");
  last.value = "last";
  last.textContent = "Последний день";
  sel.appendChild(last);
}

function setScheduleMode(mode) {
  currentMode = mode;
  document.querySelectorAll(".mode-tab").forEach((btn) => {
    btn.classList.toggle("is-active", btn.dataset.mode === mode);
  });
  document.querySelectorAll("[data-schedule-panel]").forEach((panel) => {
    panel.hidden = panel.dataset.schedulePanel !== mode;
  });
  updateNextRunPreview();
}

function parseNumberList(text, min, max) {
  if (!text || !text.trim()) return null;
  const items = text
    .split(/[,;\s]+/)
    .map((s) => s.trim())
    .filter(Boolean)
    .map((s) => Number(s))
    .filter((n) => !Number.isNaN(n) && n >= min && n <= max);
  return items.length ? items : null;
}

function parseDayOfMonthList(text) {
  if (!text || !text.trim()) return null;
  const items = text
    .split(/[,;\s]+/)
    .map((s) => s.trim())
    .filter(Boolean)
    .map((s) => (s.toLowerCase() === "last" ? "last" : Number(s)))
    .filter((v) => v === "last" || (!Number.isNaN(v) && v >= 1 && v <= 31));
  return items.length ? items : null;
}

function buildScheduleFromForm() {
  if (!$("job-schedule-enabled").checked) return null;

  if (currentMode === "daily") {
    const t = parseTime($("sch-daily-time").value);
    return { mode: "daily", hour: t.hour, minute: t.minute };
  }
  if (currentMode === "weekly") {
    const weekdays = [...document.querySelectorAll("#sch-weekdays input:checked")].map((el) =>
      Number(el.value)
    );
    const t = parseTime($("sch-weekly-time").value);
    return { mode: "weekly", weekdays, hour: t.hour, minute: t.minute };
  }
  if (currentMode === "monthly") {
    const raw = $("sch-monthly-day").value;
    const dayOfMonth = raw === "last" ? "last" : Number(raw);
    const t = parseTime($("sch-monthly-time").value);
    return { mode: "monthly", dayOfMonth, hour: t.hour, minute: t.minute };
  }
  if (currentMode === "interval") {
    const every = Number($("sch-interval-every").value) || 1;
    const unit = $("sch-interval-unit").value;
    const from = $("sch-window-from").value || null;
    const to = $("sch-window-to").value || null;
    const schedule = { mode: "interval", every, unit };
    if (from && to) {
      schedule.windowFrom = from;
      schedule.windowTo = to;
    }
    return schedule;
  }
  // advanced
  const t = parseTime($("sch-adv-time").value);
  return {
    mode: "advanced",
    months: parseNumberList($("sch-adv-months").value, 1, 12),
    weekdays: parseNumberList($("sch-adv-weekdays").value, 1, 7),
    daysOfMonth: parseDayOfMonthList($("sch-adv-dom").value),
    hour: t.hour,
    minute: t.minute,
  };
}

async function updateNextRunPreview() {
  const el = $("next-run-preview");
  if (!$("job-schedule-enabled").checked) {
    el.textContent = "Следующий запуск: — (расписание выключено)";
    return;
  }
  const schedule = buildScheduleFromForm();
  if (schedule?.mode === "weekly" && (!schedule.weekdays || !schedule.weekdays.length)) {
    el.textContent = "Следующий запуск: выберите хотя бы один день недели";
    return;
  }
  try {
    const next = await invoke("preview_next_run", {
      schedule,
      lastTriggeredAt: editingLastTriggered,
    });
    el.textContent = next
      ? `Следующий запуск: ${formatNextRun(next)}`
      : "Следующий запуск: не удалось вычислить";
  } catch (err) {
    el.textContent = `Следующий запуск: ошибка (${err})`;
  }
}

function applyScheduleToForm(schedule) {
  const enabled = !!schedule;
  $("job-schedule-enabled").checked = enabled;
  $("schedule-fields").hidden = !enabled;
  if (!schedule) {
    setScheduleMode("daily");
    updateNextRunPreview();
    return;
  }
  setScheduleMode(schedule.mode || "daily");
  if (schedule.mode === "daily") {
    $("sch-daily-time").value = formatTime(schedule.hour, schedule.minute);
  } else if (schedule.mode === "weekly") {
    document.querySelectorAll("#sch-weekdays input").forEach((el) => {
      el.checked = (schedule.weekdays || []).includes(Number(el.value));
    });
    $("sch-weekly-time").value = formatTime(schedule.hour, schedule.minute);
  } else if (schedule.mode === "monthly") {
    $("sch-monthly-day").value =
      schedule.dayOfMonth === "last" ? "last" : String(schedule.dayOfMonth);
    $("sch-monthly-time").value = formatTime(schedule.hour, schedule.minute);
  } else if (schedule.mode === "interval") {
    $("sch-interval-every").value = schedule.every || 30;
    $("sch-interval-unit").value = schedule.unit || "minutes";
    $("sch-window-from").value = schedule.windowFrom || "";
    $("sch-window-to").value = schedule.windowTo || "";
  } else if (schedule.mode === "advanced") {
    $("sch-adv-months").value = (schedule.months || []).join(",");
    $("sch-adv-weekdays").value = (schedule.weekdays || []).join(",");
    $("sch-adv-dom").value = (schedule.daysOfMonth || []).join(",");
    $("sch-adv-time").value = formatTime(schedule.hour, schedule.minute);
  }
  updateNextRunPreview();
}

function openJobModal(job = null) {
  $("job-modal").hidden = false;
  $("job-modal-title").textContent = job ? "Редактировать задание" : "Новое задание";
  $("btn-delete-job").hidden = !job;
  $("job-id").value = job?.id || "";
  $("job-name").value = job?.name || "";
  $("job-source").value = job?.source || "";
  $("job-destination").value = job?.destination || "";
  const format = job?.format || "copy";
  document.querySelectorAll('input[name="job-format"]').forEach((el) => {
    el.checked = el.value === format;
  });
  $("job-zip-level").value = String(job?.zipCompressionLevel ?? 6);
  updateZipLevelVisibility();
  $("job-max-age").value = job?.retention?.maxAgeDays ?? 30;
  $("job-max-count").value = job?.retention?.maxCount ?? 20;
  const retentionOn = !!(
    job?.retention?.maxAgeDays != null || job?.retention?.maxCount != null
  );
  $("job-retention-enabled").checked = retentionOn;
  updateRetentionFieldsVisibility();
  $("job-delete-source").checked = !!job?.deleteSourceAfter;
  editingLastTriggered = job?.lastTriggeredAt || null;
  applyScheduleToForm(job?.schedule || null);
  updateScheduleFieldsVisibility();
}

function closeJobModal() {
  $("job-modal").hidden = true;
  editingLastTriggered = null;
}

async function pickPath({ directory = false, multiple = false } = {}) {
  const selected = await open({
    directory,
    multiple,
    title: directory ? "Выберите папку" : "Выберите файл",
  });
  if (selected == null) return null;
  return Array.isArray(selected) ? selected[0] : selected;
}

function renderJobs(jobs) {
  const root = $("jobs-list");
  if (!jobs.length) {
    root.className = "jobs-list empty-state";
    root.textContent = "Нет заданий — нажмите «Добавить задание»";
    return;
  }
  root.className = "jobs-list";
  root.innerHTML = jobs
    .map((view) => {
      const job = view;
      const running = !!view.running;
      return `
      <article class="job-card" data-id="${job.id}">
        <div class="job-card-top">
          <div>
            <h3 class="job-title">${escapeHtml(job.name)}</h3>
            <p class="job-path">${escapeHtml(job.source)} → ${escapeHtml(job.destination)}</p>
          </div>
          <div class="job-actions">
            <button type="button" class="btn btn-primary btn-run" data-id="${job.id}" ${
              running ? "disabled" : ""
            }>
              ${running ? "Идёт бэкап…" : "Запустить"}
            </button>
            <button type="button" class="btn btn-edit" data-id="${job.id}">Редактировать</button>
          </div>
        </div>
        <div class="job-meta">
          <span class="badge">${escapeHtml(describeSchedule(job.schedule))}</span>
          <span class="badge">${job.format === "zip" ? `ZIP · ${job.zipCompressionLevel ?? 6}` : "копия"}</span>
          <span class="badge">${job.schedule ? "по расписанию" : "вручную"}</span>
          ${
            job.deleteSourceAfter
              ? `<span class="badge is-err">удалять источник</span>`
              : ""
          }
          ${
            running
              ? `<span class="badge is-running">выполняется</span>`
              : view.nextRun
                ? `<span class="badge">след.: ${escapeHtml(formatNextRun(view.nextRun))}</span>`
                : ""
          }
        </div>
      </article>`;
    })
    .join("");

  root.querySelectorAll(".btn-run").forEach((btn) => {
    btn.addEventListener("click", () => runJob(btn.dataset.id));
  });
  root.querySelectorAll(".btn-edit").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const list = await invoke("list_jobs");
      const job = list.find((j) => j.id === btn.dataset.id);
      if (job) openJobModal(job);
    });
  });
}

function escapeHtml(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

async function refreshJobs() {
  try {
    const jobs = await invoke("list_jobs");
    renderJobs(jobs);
  } catch (err) {
    setStatus(`Ошибка загрузки заданий: ${err}`);
  }
}

async function runJob(id) {
  setStatus("Запуск бэкапа…");
  try {
    const result = await invoke("run_job", { id });
    if (result.success) {
      setStatus(`Готово: ${result.versionPath}`);
    } else {
      setStatus(`Ошибка: ${result.error}`);
    }
  } catch (err) {
    setStatus(`Ошибка запуска: ${err}`);
  } finally {
    refreshJobs();
    refreshHistory();
  }
}

function renderHistory(items) {
  const root = $("history-list");
  if (!items.length) {
    root.className = "history-list empty-state";
    root.textContent = "Записей пока нет";
    return;
  }
  root.className = "history-list";
  root.innerHTML = items
    .map(
      (h) => `
    <article class="history-card">
      <div class="history-top">
        <strong>${escapeHtml(h.jobName)}</strong>
        <span class="badge ${h.success ? "is-ok" : "is-err"}">${
          h.success ? "успех" : "ошибка"
        }</span>
      </div>
      <div class="muted">${escapeHtml(formatNextRun(h.finishedAt))}</div>
      ${
        h.versionPath
          ? `<p class="history-msg">${escapeHtml(h.versionPath)}</p>`
          : ""
      }
      ${h.error ? `<p class="history-msg">${escapeHtml(h.error)}</p>` : ""}
      <div class="history-actions">
        ${
          h.versionsDeleted
            ? `<span class="badge">удалено версий: ${h.versionsDeleted}</span>`
            : ""
        }
        ${
          h.versionPath
            ? `<button type="button" class="btn btn-open-dest" data-path="${escapeHtml(
                h.versionPath
              )}">Открыть папку назначения</button>`
            : ""
        }
      </div>
    </article>`
    )
    .join("");

  root.querySelectorAll(".btn-open-dest").forEach((btn) => {
    btn.addEventListener("click", async () => {
      try {
        await invoke("open_destination_folder", { path: btn.dataset.path });
      } catch (err) {
        setStatus(`Не удалось открыть папку: ${err}`);
      }
    });
  });
}

async function refreshHistory() {
  try {
    const items = await invoke("get_history");
    renderHistory(items);
  } catch (err) {
    setStatus(`Ошибка истории: ${err}`);
  }
}

async function refreshSettings() {
  const status = $("autostart-status");
  try {
    const enabled = await invoke("get_autostart_enabled");
    $("setting-autostart").checked = !!enabled;
    status.textContent = enabled ? "Автозапуск включён." : "Автозапуск выключен.";
    const dataDir = await invoke("get_data_dir");
    $("data-dir-path").textContent = dataDir;
  } catch (err) {
    status.textContent = `Ошибка: ${err}`;
  }
}

function collectJobInput() {
  const format = document.querySelector('input[name="job-format"]:checked')?.value || "copy";
  const retention = {};
  if ($("job-retention-enabled").checked) {
    const maxAgeRaw = $("job-max-age").value;
    const maxCountRaw = $("job-max-count").value;
    if (maxAgeRaw) retention.maxAgeDays = Number(maxAgeRaw);
    if (maxCountRaw) retention.maxCount = Number(maxCountRaw);
  }

  return {
    id: $("job-id").value || null,
    name: $("job-name").value.trim(),
    source: $("job-source").value.trim(),
    destination: $("job-destination").value.trim(),
    format,
    zipCompressionLevel: Number($("job-zip-level").value) || 6,
    schedule: buildScheduleFromForm(),
    retention,
    deleteSourceAfter: $("job-delete-source").checked,
  };
}

function updateZipLevelVisibility() {
  const format = document.querySelector('input[name="job-format"]:checked')?.value || "copy";
  $("zip-level-wrap").hidden = format !== "zip";
}

function updateScheduleFieldsVisibility() {
  const on = $("job-schedule-enabled").checked;
  $("schedule-fields").hidden = !on;
  if (on) updateNextRunPreview();
  else $("next-run-preview").textContent = "Следующий запуск: — (расписание выключено)";
}

function updateRetentionFieldsVisibility() {
  $("retention-fields").hidden = !$("job-retention-enabled").checked;
}

function setupJobForm() {
  $("btn-add-job").addEventListener("click", () => openJobModal());
  document.querySelectorAll("[data-close-modal]").forEach((el) => {
    el.addEventListener("click", closeJobModal);
  });

  document.querySelectorAll('input[name="job-format"]').forEach((el) => {
    el.addEventListener("change", updateZipLevelVisibility);
  });

  $("job-schedule-enabled").addEventListener("change", updateScheduleFieldsVisibility);

  $("job-retention-enabled").addEventListener("change", updateRetentionFieldsVisibility);

  document.querySelectorAll(".mode-tab").forEach((btn) => {
    btn.addEventListener("click", () => setScheduleMode(btn.dataset.mode));
  });

  [
    "sch-daily-time",
    "sch-weekly-time",
    "sch-monthly-time",
    "sch-monthly-day",
    "sch-interval-every",
    "sch-interval-unit",
    "sch-window-from",
    "sch-window-to",
    "sch-adv-months",
    "sch-adv-weekdays",
    "sch-adv-dom",
    "sch-adv-time",
  ].forEach((id) => {
    $(id)?.addEventListener("input", updateNextRunPreview);
    $(id)?.addEventListener("change", updateNextRunPreview);
  });
  document.querySelectorAll("#sch-weekdays input").forEach((el) => {
    el.addEventListener("change", updateNextRunPreview);
  });

  $("btn-pick-source-file").addEventListener("click", async () => {
    const path = await pickPath({ directory: false });
    if (path) $("job-source").value = path;
  });
  $("btn-pick-source-dir").addEventListener("click", async () => {
    const path = await pickPath({ directory: true });
    if (path) $("job-source").value = path;
  });
  $("btn-pick-dest").addEventListener("click", async () => {
    const path = await pickPath({ directory: true });
    if (path) $("job-destination").value = path;
  });

  $("job-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const input = collectJobInput();
    if (input.schedule?.mode === "weekly" && !input.schedule.weekdays?.length) {
      setStatus("Для еженедельного расписания выберите дни недели");
      return;
    }
    try {
      await invoke("save_job", { input });
      closeJobModal();
      setStatus("Задание сохранено");
      refreshJobs();
    } catch (err) {
      setStatus(`Ошибка сохранения: ${err}`);
    }
  });

  $("btn-delete-job").addEventListener("click", async () => {
    const id = $("job-id").value;
    if (!id) return;
    if (!confirm("Удалить это задание?")) return;
    try {
      await invoke("remove_job", { id });
      closeJobModal();
      setStatus("Задание удалено");
      refreshJobs();
    } catch (err) {
      setStatus(`Ошибка удаления: ${err}`);
    }
  });
}

function setupSettings() {
  $("setting-autostart").addEventListener("change", async () => {
    const checkbox = $("setting-autostart");
    const status = $("autostart-status");
    status.textContent = "Сохранение…";
    try {
      await invoke("set_autostart_enabled", { enabled: checkbox.checked });
      status.textContent = checkbox.checked
        ? "Автозапуск включён."
        : "Автозапуск выключен.";
    } catch (err) {
      checkbox.checked = !checkbox.checked;
      status.textContent = `Ошибка автозапуска: ${err}`;
    }
  });
  $("btn-refresh-history").addEventListener("click", refreshHistory);
}

async function setupEvents() {
  await listen("jobs-changed", () => refreshJobs());
  await listen("history-changed", () => refreshHistory());
  await listen("backup-status", () => refreshJobs());
}

async function ensureNotifications() {
  try {
    const notification = window.__TAURI__?.notification;
    if (!notification) return;
    let granted = await notification.isPermissionGranted();
    if (!granted) {
      const perm = await notification.requestPermission();
      granted = perm === "granted";
    }
  } catch {
    // тосты необязательны для работы приложения
  }
}

window.addEventListener("DOMContentLoaded", async () => {
  fillMonthlyDaySelect();
  setupTabs();
  setupJobForm();
  setupSettings();
  await ensureNotifications();
  await setupEvents();
  await refreshJobs();
  await refreshHistory();
  await refreshSettings();
  setStatus("Готово · закрытие окна скрывает в трей");
});
