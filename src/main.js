const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const saveDirEl = () => document.querySelector("#save-dir");
const autostartEl = () => document.querySelector("#autostart");
const statusEl = () => document.querySelector("#status");

function applySettings(settings) {
  saveDirEl().value = settings.save_dir ?? "";
  autostartEl().checked = !!settings.autostart;
  statusEl().textContent = settings.last_message ?? "";
}

async function refresh() {
  const settings = await invoke("get_settings");
  applySettings(settings);
}

window.addEventListener("DOMContentLoaded", async () => {
  document.querySelector("#pick-dir").addEventListener("click", async () => {
    const settings = await invoke("pick_save_dir");
    applySettings(settings);
  });

  autostartEl().addEventListener("change", async () => {
    const enabled = autostartEl().checked;
    try {
      const settings = await invoke("set_autostart", { enabled });
      applySettings(settings);
      statusEl().textContent = enabled
        ? "Автозагрузка включена"
        : "Автозагрузка выключена";
    } catch (err) {
      autostartEl().checked = !enabled;
      statusEl().textContent = `Ошибка автозагрузки: ${err}`;
    }
  });

  document.querySelector("#open-dir").addEventListener("click", async () => {
    await invoke("open_save_dir");
  });

  document.querySelector("#shot-full").addEventListener("click", async () => {
    try {
      const result = await invoke("capture_screen_cmd");
      statusEl().textContent = `Сохранено: ${result.path}`;
    } catch (err) {
      statusEl().textContent = `Ошибка: ${err}`;
    }
  });

  document.querySelector("#shot-window").addEventListener("click", async () => {
    try {
      const result = await invoke("capture_window_cmd");
      statusEl().textContent = `Сохранено: ${result.path}`;
    } catch (err) {
      statusEl().textContent = `Ошибка: ${err}`;
    }
  });

  await listen("status", (event) => {
    statusEl().textContent = event.payload;
  });

  await listen("capture-saved", (event) => {
    const { path, mode, app_name } = event.payload;
    if (mode === "window" && app_name) {
      statusEl().textContent = `Окно [${app_name}]: ${path}`;
    } else {
      statusEl().textContent = `Экран: ${path}`;
    }
  });

  await listen("settings-changed", (event) => {
    applySettings(event.payload);
  });

  await refresh();
});
