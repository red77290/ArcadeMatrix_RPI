import { API, authHeaders } from './api.js';
import { t, setLanguage, SUPPORTED_LANGUAGES } from './i18n.js';
import './components/toast.js';
import { initDynamicEngines, invalidateCachedEndpoint, GLOBAL_TIMEZONES } from './dynamic_engines.js';
import { initGifLibrary } from './gif_library.js';

let selectedOtaFile = null;

window.toggleSidebar = function() {
  const sidebar = document.getElementById('sidebar');
  const overlay = document.getElementById('sidebar-overlay');
  if (sidebar) sidebar.classList.toggle('open');
  if (overlay) overlay.classList.toggle('open');
};

window.switchTab = function(tabId) {
  if (window.event && window.event.currentTarget) {
    document.querySelectorAll('#page-display .tab-btn').forEach(btn => {
      btn.classList.remove('active');
    });
    window.event.currentTarget.classList.add('active');
  }

  // Update panes
  document.querySelectorAll('#page-display .tab-pane').forEach(pane => {
    pane.classList.remove('active');
  });
  const pane = document.getElementById('tab-' + tabId);
  if (pane) pane.classList.add('active');
};
window.switchDisplayTab = window.switchTab;

function scrollActiveTabIntoView(container) {
  if (!container) return;
  const activeBtn = container.querySelector('.tab-btn.active');
  if (!activeBtn) return;
  const targetLeft = Math.max(0, activeBtn.offsetLeft - Math.round((container.clientWidth - activeBtn.offsetWidth) / 2));
  container.scrollTo({ left: targetLeft, behavior: 'smooth' });
}

window.switchSystemTab = function(tabId) {
  const tabsBar = document.querySelector('#page-system > .tabs');
  document.querySelectorAll('#page-system > .tabs > .tab-btn').forEach(btn => {
    const oc = btn.getAttribute('onclick') || '';
    btn.classList.toggle('active', oc.includes(`'${tabId}'`));
  });
  scrollActiveTabIntoView(tabsBar);

  document.querySelectorAll('#page-system > .tab-pane').forEach(pane => {
    pane.classList.remove('active');
  });
  const pane = document.getElementById('sys-tab-' + tabId);
  if (pane) pane.classList.add('active');
};

window.openOtaUpdateScreen = function() {
  switchPage('system');
  window.switchSystemTab('ota');
};

window.switchMqttSubTab = function(sub) {
  const container = document.getElementById('sys-tab-mqtt');
  if (!container) return;
  const subBar = container.querySelector('.tabs');
  const buttons = container.querySelectorAll('.tabs .tab-btn');
  const panes = container.querySelectorAll('.mqtt-subtab-pane');
  panes.forEach(p => p.style.display = 'none');
  buttons.forEach(b => b.classList.remove('active'));
  const targetPane = document.getElementById('mqtt-subtab-' + sub);
  if (targetPane) targetPane.style.display = 'block';
  buttons.forEach(b => {
    if (b.getAttribute('onclick') && b.getAttribute('onclick').includes("'" + sub + "'")) {
      b.classList.add('active');
    }
  });
  scrollActiveTabIntoView(subBar);
};

window.syncQuickMqttUi = function(enabled) {
  const isOn = !!enabled;
  const sbChk = document.getElementById('quick-mqtt-toggle-sidebar');
  const dsChk = document.getElementById('quick-mqtt-toggle-dash');
  const sbDot = document.getElementById('sidebar-sync-dot');
  const dsDot = document.getElementById('dash-sync-dot');
  const sbWrap = document.getElementById('sidebar-sync-quick');
  const dsSub = document.getElementById('dash-sync-status-text');
  const selMqtt = document.getElementById('hw-mqtt-enable');

  if (sbChk) sbChk.checked = isOn;
  if (dsChk) dsChk.checked = isOn;
  if (sbDot) sbDot.classList.toggle('online', isOn);
  if (dsDot) dsDot.classList.toggle('online', isOn);
  if (sbWrap) sbWrap.classList.toggle('active', isOn);
  if (dsSub) {
    const key = isOn ? 'quick_sync_on' : 'quick_sync_off';
    dsSub.setAttribute('data-i18n', key);
    dsSub.textContent = t(key, isOn ? 'Active — Recalbox / Batocera / RetroPie' : 'Paused — Idle rotation active');
  }
  if (selMqtt) selMqtt.value = isOn ? '1' : '0';
  if (window.__sysConfig && window.__sysConfig.mqtt) {
    window.__sysConfig.mqtt.enabled = isOn;
  }
};

window.openConsoleSyncSettings = function() {
  const sidebar = document.getElementById('sidebar');
  const overlay = document.getElementById('sidebar-overlay');
  if (sidebar) sidebar.classList.remove('open');
  if (overlay) overlay.classList.remove('open');

  switchPage('system');
  window.switchSystemTab('mqtt');
  window.switchMqttSubTab('frontendsync');
  const content = document.getElementById('content');
  if (content) content.scrollTop = 0;
  window.scrollTo({ top: 0, behavior: 'smooth' });
  requestAnimationFrame(() => {
    scrollActiveTabIntoView(document.querySelector('#page-system > .tabs'));
    scrollActiveTabIntoView(document.querySelector('#sys-tab-mqtt .tabs'));
  });
};

function initQuickMqttControls() {
  const sbChk = document.getElementById('quick-mqtt-toggle-sidebar');
  const dsChk = document.getElementById('quick-mqtt-toggle-dash');
  const handleToggle = async (nextState) => {
    const prevState = !nextState;
    if (sbChk) sbChk.disabled = true;
    if (dsChk) dsChk.disabled = true;
    window.syncQuickMqttUi(nextState);
    try {
      await API.post('/api/system', { mqtt_enabled: nextState });
      window.showToast(
        nextState
          ? t('quick_sync_toast_on', 'Console Sync (MQTT) enabled!')
          : t('quick_sync_toast_off', 'Console Sync (MQTT) paused — idle rotation resumed'),
        nextState ? 'success' : 'info'
      );
    } catch (_) {
      window.syncQuickMqttUi(prevState);
      window.showToast(t('quick_sync_toast_err', 'Failed to update Console Sync state'), 'error');
    } finally {
      if (sbChk) sbChk.disabled = false;
      if (dsChk) dsChk.disabled = false;
    }
  };

  [sbChk, dsChk].forEach(chk => {
    if (chk && !chk.dataset.boundQuickMqtt) {
      chk.dataset.boundQuickMqtt = '1';
      chk.addEventListener('change', (e) => handleToggle(!!e.target.checked));
    }
  });

  ['btn-goto-sync-sidebar', 'btn-goto-sync-dash'].forEach(id => {
    const btn = document.getElementById(id);
    if (btn && !btn.dataset.boundQuickGear) {
      btn.dataset.boundQuickGear = '1';
      btn.addEventListener('click', () => window.openConsoleSyncSettings());
    }
  });
}

document.addEventListener('DOMContentLoaded', () => {
  initQuickMqttControls();
  initNavigation();
  initDashboard();
  initOta();
  loadVersion();
  initMessagePage();
  initFighterOverlay();
  initGifLibrary();
  initNetworkSettings();
  initSettings();
  initDynamicEngines();
});

export function switchPage(pageName) {
  document.querySelectorAll('.nav-item').forEach(i => i.classList.remove('active'));
  document.querySelectorAll('.page').forEach(p => p.classList.remove('active'));

  const navItem = document.querySelector(`.nav-item[data-page="${pageName}"]`);
  const pageEl = document.getElementById(`page-${pageName}`);
  if (navItem) navItem.classList.add('active');
  if (pageEl) pageEl.classList.add('active');
  localStorage.setItem('activePage', pageName);

  const sidebar = document.getElementById('sidebar');
  const overlay = document.getElementById('sidebar-overlay');
  if (sidebar) sidebar.classList.remove('open');
  if (overlay) overlay.classList.remove('open');

  if (pageName === 'signs') {
    initSignsStudio();
  }
}
window.switchPage = switchPage;
window.switchToPage = switchPage;

function initNavigation() {
  const overlay = document.getElementById('sidebar-overlay');
  if (overlay) {
    overlay.addEventListener('click', () => {
      const sidebar = document.getElementById('sidebar');
      if (sidebar) sidebar.classList.remove('open');
      overlay.classList.remove('open');
    });
  }

  document.querySelectorAll('.nav-item').forEach(item => {
    item.addEventListener('click', () => {
      const page = item.getAttribute('data-page');
      switchPage(page);
    });
  });

  const savedPage = localStorage.getItem('activePage') || 'dashboard';
  switchPage(savedPage);

  const langSelect = document.getElementById('lang-selector');
  if (langSelect) {
    langSelect.innerHTML = '';
    SUPPORTED_LANGUAGES.forEach(l => {
      const opt = document.createElement('option');
      opt.value = l.code;
      opt.textContent = l.label;
      langSelect.appendChild(opt);
    });

    const savedLang = localStorage.getItem('lang');
    const defaultLang = navigator.language.split('-')[0];
    const initialLang = savedLang || (SUPPORTED_LANGUAGES.some(l => l.code === defaultLang) ? defaultLang : 'en');
    langSelect.value = initialLang;
    setLanguage(initialLang);

    langSelect.addEventListener('change', async (e) => {
      const selected = e.target.value;
      setLanguage(selected);
      try {
        await API.post('/api/system', { lang: selected });
      } catch (err) {
        console.warn('Failed to sync lang to backend:', err);
      }
    });
  }
}

async function loadVersion() {
  try {
    const data = await API.get('/api/version?_t=' + Date.now()).catch(() => API.get('/api/stats?_t=' + Date.now())).catch(() => ({version: '--', arch: 'aarch64'}));
    const versionTag = document.getElementById('version-tag');
    const otaVer = document.getElementById('ota-current-version');
    const otaArch = document.getElementById('ota-current-arch');

    if (versionTag) versionTag.textContent = `v${data.version}`;
    if (otaVer) otaVer.textContent = `v${data.version}`;
    if (otaArch) otaArch.textContent = data.arch || 'aarch64';
  } catch (e) {
    console.error('Failed to load version:', e);
  }
}

function initDashboard() {
  const btnPower = document.getElementById('btn-power-toggle');
  if (btnPower) {
    btnPower.addEventListener('click', async () => {
      const isOff = btnPower.classList.contains('btn-power-off');
      const newState = isOff;
      try {
        await API.post('/api/system/power', { state: newState });
        btnPower.setAttribute('data-i18n', newState ? 'dash_power_off_btn' : 'dash_power_on_btn');
        btnPower.textContent = newState ? t('dash_power_off_btn', 'Turn Panel OFF') : t('dash_power_on_btn', 'Turn Panel ON');
        btnPower.className = `btn ${newState ? 'btn-power-on' : 'btn-power-off'}`;
        window.showToast(newState ? t('toast_power_on', 'Panel powered ON') : t('toast_power_off', 'Panel powered OFF'), 'info');
      } catch (e) {
        window.showToast(t('toast_power_failed', 'Failed to toggle power'), 'error');
      }
    });
  }

  const btnReboot = document.getElementById('btn-reboot');
  if (btnReboot) {
    btnReboot.addEventListener('click', async () => {
      if (confirm(t('confirm_reboot', 'Are you sure you want to reboot the system?'))) {
        try {
          await API.post('/api/system/reboot');
          window.showToast(t('toast_rebooting', 'Rebooting system...'), 'info');
        } catch (e) {
          window.showToast(t('toast_reboot_failed', 'Failed to reboot system'), 'error');
        }
      }
    });
  }

  const btnShutdown = document.getElementById('btn-shutdown');
  if (btnShutdown) {
    btnShutdown.addEventListener('click', async () => {
      if (confirm(t('confirm_shutdown', 'Are you sure you want to shutdown the system?'))) {
        try {
          await API.post('/api/system/shutdown');
          window.showToast(t('toast_shutting_down', 'Shutting down system...'), 'info');
        } catch (e) {
          window.showToast(t('toast_shutdown_failed', 'Failed to shutdown system'), 'error');
        }
      }
    });
  }

  const btnRestartApp = document.getElementById('btn-restart-app');
  if (btnRestartApp) {
    btnRestartApp.addEventListener('click', async () => {
      if (confirm(t('confirm_restart_app', 'Restart the ArcadeMatrix app? The display will go blank for a few seconds.'))) {
        try {
          await API.post('/api/system/restart');
          window.showToast(t('toast_restarting_app', 'Restarting app...'), 'info');
        } catch (e) {
          window.showToast(t('toast_restart_app_failed', 'Failed to restart app'), 'error');
        }
      }
    });
  }

  // System Info Polling (10s interval)
  const pollMetrics = async () => {
    try {
      const info = await API.get('/api/stats').catch(() => API.get('/api/system_info')).catch(() => null);
      if (!info) return;

      const cpuEl = document.getElementById('metric-cpu');
      const tempEl = document.getElementById('metric-temp');
      const ramEl = document.getElementById('metric-ram');
      const diskEl = document.getElementById('metric-disk');

      if (cpuEl && info.cpu_load !== undefined) cpuEl.textContent = `${info.cpu_load.toFixed(1)} %`;
      if (tempEl && info.temperature_c !== undefined) tempEl.textContent = `${info.temperature_c.toFixed(1)} °C`;
      if (ramEl) {
        if (info.ram_used_mb !== undefined) ramEl.textContent = `${typeof info.ram_used_mb === 'number' ? info.ram_used_mb.toFixed(1) : info.ram_used_mb} MB`;
        else if (info.free_heap !== undefined) ramEl.textContent = `${(info.free_heap / 1024).toFixed(0)} KB Free`;
      }
      if (diskEl && info.disk_free_gb !== undefined) diskEl.textContent = `${typeof info.disk_free_gb === 'number' ? info.disk_free_gb.toFixed(1) : info.disk_free_gb} GB`;
    } catch {}
  };

  pollMetrics();
  setInterval(pollMetrics, 10000);
}

function initOta() {
  const dropZone = document.getElementById('ota-drop-zone');
  const fileInput = document.getElementById('ota-file-input');
  const btnUpdate = document.getElementById('btn-ota-update');
  const fileDetails = document.getElementById('ota-file-details');
  const fileNameEl = document.getElementById('ota-filename');
  const fileSizeEl = document.getElementById('ota-filesize');
  const progressContainer = document.getElementById('ota-progress-container');
  const progressFill = document.getElementById('ota-progress-fill');
  const progressText = document.getElementById('ota-progress-text');

  if (!dropZone || !fileInput || !btnUpdate) return;

  dropZone.addEventListener('click', () => fileInput.click());

  dropZone.addEventListener('dragover', (e) => {
    e.preventDefault();
    dropZone.classList.add('drag-over');
  });

  dropZone.addEventListener('dragleave', () => dropZone.classList.remove('drag-over'));

  dropZone.addEventListener('drop', (e) => {
    e.preventDefault();
    dropZone.classList.remove('drag-over');
    if (e.dataTransfer.files.length > 0) {
      handleFileSelected(e.dataTransfer.files[0]);
    }
  });

  fileInput.addEventListener('change', () => {
    if (fileInput.files.length > 0) {
      handleFileSelected(fileInput.files[0]);
    }
  });

  function handleFileSelected(file) {
    selectedOtaFile = file;
    fileNameEl.textContent = file.name;
    fileSizeEl.textContent = `${(file.size / (1024 * 1024)).toFixed(2)} MB`;
    fileDetails.style.display = 'block';
    btnUpdate.disabled = false;
  }

  // --- 1. Online Automatic OTA (GitHub Releases) ---
  const btnCheck = document.getElementById('btn-ota-check');
  const btnAutoInstall = document.getElementById('btn-ota-auto-install');
  const onlineCard = document.getElementById('ota-online-card');
  const onlineBadge = document.getElementById('ota-online-badge');
  const onlineTargetVer = document.getElementById('ota-online-target-ver');
  const onlineSize = document.getElementById('ota-online-size');
  const onlineNotes = document.getElementById('ota-online-notes');
  const autoProgress = document.getElementById('ota-auto-progress');
  const autoProgressText = document.getElementById('ota-auto-progress-text');

  const autoCheckCheckbox = document.getElementById('ota-auto-check-enabled');
  const sidebarOtaBadge = document.getElementById('sidebar-ota-badge');

  let latestDownloadUrl = null;
  let targetVersionName = '';

  const applyOtaCheckResponse = (data, isSilent = false) => {
    if (!data || data.status === 'error') {
      if (!isSilent && data?.message) {
        window.showToast(`❌ ${data.message}`, 'error');
      }
      return;
    }

    if (onlineCard) onlineCard.style.display = 'block';
    targetVersionName = data.latest_version;
    if (onlineTargetVer) onlineTargetVer.textContent = `v${data.latest_version}`;

    if (onlineSize) {
      if (data.asset_size) {
        onlineSize.textContent = `${(data.asset_size / (1024 * 1024)).toFixed(1)} MB (${data.current_arch})`;
      } else {
        onlineSize.textContent = data.current_arch;
      }
    }

    if (onlineNotes) {
      if (data.release_notes) {
        onlineNotes.textContent = data.release_notes;
        onlineNotes.style.display = 'block';
      } else {
        onlineNotes.style.display = 'none';
      }
    }

    if (data.update_available && data.download_url) {
      latestDownloadUrl = data.download_url;
      if (onlineBadge) {
        onlineBadge.className = 'badge badge-accent';
        onlineBadge.textContent = 'New Update Available';
      }
      if (btnAutoInstall) {
        btnAutoInstall.style.display = 'inline-block';
        btnAutoInstall.textContent = `⬇️ Download & Install v${data.latest_version}`;
      }
      if (sidebarOtaBadge) {
        sidebarOtaBadge.style.display = 'inline-block';
        sidebarOtaBadge.textContent = `⬆ v${data.latest_version}`;
      }
      if (isSilent) {
        const msg = t('ota_update_toast', '🎉 Update v{ver} available — click to update').replace('{ver}', data.latest_version);
        window.showToast(msg, 'info', { duration: 9000, onClick: window.openOtaUpdateScreen });
      } else {
        window.showToast(`🎉 New update v${data.latest_version} available!`, 'success');
      }
    } else {
      latestDownloadUrl = null;
      if (onlineBadge) {
        onlineBadge.className = 'badge';
        onlineBadge.textContent = 'Up to Date';
      }
      if (btnAutoInstall) btnAutoInstall.style.display = 'none';
      if (sidebarOtaBadge) sidebarOtaBadge.style.display = 'none';
      if (!isSilent) {
        window.showToast(`✅ You are already on the latest version (v${data.current_version}).`, 'info');
      }
    }
  };

  if (autoCheckCheckbox && !autoCheckCheckbox._boundChange) {
    autoCheckCheckbox._boundChange = true;
    autoCheckCheckbox.addEventListener('change', async () => {
      const enabled = !!autoCheckCheckbox.checked;
      try {
        await API.post('/api/system', { ota_auto_check: enabled });
        if (window.__sysConfig && window.__sysConfig.system) {
          window.__sysConfig.system.ota_auto_check = enabled;
        }
      } catch (_) {}
    });
  }

  const OTA_WORKER_URL = 'https://arcadematrix-ota-stats.red77290.workers.dev/v1/ota/releases';
  const GITHUB_RPI_RELEASES_URL = 'https://api.github.com/repos/red77290/ArcadeMatrix_RPI/releases';

  function isUsableUuidV4(id) {
    if (typeof id !== 'string') return false;
    const s = id.trim().toLowerCase();
    if (!/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(s)) return false;
    if (/^0{8}-0{4}-40{3}-[89ab]0{3}-0{12}$/.test(s)) return false;
    if (s === 'a4074101-8139-44a4-920e-0ecddf62503c') return false;
    return true;
  }

  function resolveInstallUuid(deviceUuid) {
    if (isUsableUuidV4(deviceUuid)) {
      const clean = deviceUuid.trim().toLowerCase();
      try { localStorage.setItem('am_install_id', clean); } catch (_) {}
      return clean;
    }
    try {
      const cached = localStorage.getItem('am_install_id');
      if (isUsableUuidV4(cached)) return cached.trim().toLowerCase();
      if (window.crypto && typeof window.crypto.randomUUID === 'function') {
        const gen = window.crypto.randomUUID().toLowerCase();
        localStorage.setItem('am_install_id', gen);
        return gen;
      }
    } catch (_) {}
    return '';
  }

  function parseRpiSemver(raw) {
    const clean = String(raw || '').trim().replace(/^[vV]/, '');
    const [mainPart, prePart] = clean.split('-', 2);
    const nums = (mainPart || '').split('.').map((n) => parseInt(n, 10));
    if (!nums.length || Number.isNaN(nums[0])) return null;
    let pre = null;
    if (prePart) {
      const lower = prePart.toLowerCase();
      pre = {
        name: lower.replace(/[^a-z]/g, ''),
        num: parseInt(lower.replace(/[^0-9]/g, ''), 10) || 0,
      };
    }
    return { major: nums[0] || 0, minor: nums[1] || 0, patch: nums[2] || 0, pre };
  }

  function isSemverStrictlyLower(currStr, latStr) {
    const c = parseRpiSemver(currStr);
    const l = parseRpiSemver(latStr);
    if (!c || !l) return false;
    if (c.major !== l.major) return c.major < l.major;
    if (c.minor !== l.minor) return c.minor < l.minor;
    if (c.patch !== l.patch) return c.patch < l.patch;
    if (!c.pre && !l.pre) return false;
    if (c.pre && !l.pre) return true;
    if (!c.pre && l.pre) return false;
    if (c.pre.name !== l.pre.name) return c.pre.name < l.pre.name;
    return c.pre.num < l.pre.num;
  }

  async function checkOtaUpdateViaWebClient(sendMetrics = true, prefetchedVerInfo = null) {
    const verInfo = prefetchedVerInfo || await API.getVersion();
    const currentVersion = String(verInfo.version || '0.0.0').trim().replace(/^[vV]/, '');
    const currentArch = String(verInfo.arch || 'aarch64');
    const installId = sendMetrics ? resolveInstallUuid(verInfo.install_id) : '';
    const qs = new URLSearchParams({ p: 'rpi' });
    if (installId) {
      qs.set('id', installId);
      qs.set('v', currentVersion);
      qs.set('hw', verInfo.hw || 'rpi_other');
      if (verInfo.os) qs.set('os', verInfo.os);
      if (verInfo.res) qs.set('res', verInfo.res);
    }

    let releases = null;
    try {
      const wRes = await fetch(`${OTA_WORKER_URL}?${qs.toString()}`, {
        signal: AbortSignal.timeout(4500),
      });
      if (wRes.ok) {
        const parsed = await wRes.json();
        if (Array.isArray(parsed) && parsed.length > 0) {
          releases = parsed;
          if (installId && currentVersion && currentVersion !== '0.0.0' && currentVersion !== '--') {
            try {
              localStorage.setItem('am_last_ota_auto_check_ts', String(Date.now()));
              localStorage.setItem('am_last_ota_auto_check_ver', currentVersion);
            } catch (_) {}
          }
        }
      }
    } catch (_) {}

    if (!releases) {
      try {
        const ghRes = await fetch(GITHUB_RPI_RELEASES_URL, {
          headers: { Accept: 'application/vnd.github+json' },
          signal: AbortSignal.timeout(8000),
        });
        if (ghRes.ok) {
          const parsed = await ghRes.json();
          if (Array.isArray(parsed) && parsed.length > 0) releases = parsed;
        }
      } catch (_) {}
    }

    if (!releases) {
      return await API.checkOtaUpdate();
    }

    const latestRel = releases[0];
    const latestVersion = String(latestRel.tag_name || '').replace(/^[vV]/, '');
    const is64 = currentArch.includes('aarch64') || currentArch.includes('arm64');
    let matchingAsset = null;
    for (const asset of latestRel.assets || []) {
      const nl = String(asset.name || '').toLowerCase();
      if (nl.endsWith('.img.xz') || nl.endsWith('.zip') || nl.endsWith('.tar.gz') || nl.includes('sdcard')) continue;
      if (is64 && (nl.includes('aarch64') || nl.includes('arm64'))) {
        matchingAsset = asset;
        break;
      }
      if (!is64 && (nl.includes('armv7') || nl.includes('armhf') || (nl.includes('arm') && !nl.includes('arm64')))) {
        matchingAsset = asset;
        break;
      }
    }

    return {
      current_version: currentVersion,
      current_arch: currentArch,
      latest_version: latestVersion,
      update_available: isSemverStrictlyLower(currentVersion, latestVersion),
      release_name: latestRel.name || latestRel.tag_name || latestVersion,
      release_notes: latestRel.body || '',
      published_at: latestRel.published_at || '',
      download_url: matchingAsset ? matchingAsset.browser_download_url : null,
      asset_name: matchingAsset ? matchingAsset.name : null,
      asset_size: matchingAsset ? matchingAsset.size : null,
    };
  }

  window.runSilentOtaAutoCheck = async (force = false) => {
    const autoEnabled = window.__sysConfig?.system?.ota_auto_check !== false;
    if (!force && !autoEnabled) return;
    try {
      const verInfo = await API.getVersion();
      const curVer = String(verInfo?.version || '').trim().replace(/^[vV]/, '');
      const now = Date.now();
      const lastTs = parseInt(localStorage.getItem('am_last_ota_auto_check_ts') || '0', 10) || 0;
      const lastVer = String(localStorage.getItem('am_last_ota_auto_check_ver') || '').trim().replace(/^[vV]/, '');
      const versionChanged = Boolean(curVer && curVer !== '--' && curVer !== lastVer);
      const TWELVE_HOURS_MS = 12 * 60 * 60 * 1000;
      if (!force && !versionChanged && (now - lastTs) < TWELVE_HOURS_MS) return;
      const data = await checkOtaUpdateViaWebClient(autoEnabled, verInfo);
      applyOtaCheckResponse(data, true);
    } catch (_) {}
  };

  if (btnCheck) {
    btnCheck.addEventListener('click', async () => {
      btnCheck.disabled = true;
      btnCheck.textContent = '⏳ Checking GitHub...';
      window.showToast('Checking GitHub for latest release...', 'info');

      try {
        const autoEnabled = window.__sysConfig?.system?.ota_auto_check !== false;
        const data = await checkOtaUpdateViaWebClient(autoEnabled);
        applyOtaCheckResponse(data, false);
      } catch (err) {
        window.showToast(`❌ Failed to check updates: ${err.message || err.status}`, 'error');
      } finally {
        btnCheck.disabled = false;
        btnCheck.textContent = '🔍 Check for Updates';
      }
    });
  }

  if (btnAutoInstall) {
    btnAutoInstall.addEventListener('click', async () => {
      if (!confirm(`⚠️ Download and install ArcadeMatrix v${targetVersionName || ''} from GitHub? The service will automatically restart.`)) {
        return;
      }

      btnCheck.disabled = true;
      btnAutoInstall.disabled = true;
      autoProgress.style.display = 'block';
      autoProgressText.textContent = 'Downloading binary from GitHub & verifying...';
      window.showToast('Downloading firmware from GitHub...', 'info');

      try {
        const oldVersionData = await API.getVersion().catch(() => null);
        const oldVer = oldVersionData?.version || '';

        const resp = await API.triggerAutoOta(latestDownloadUrl);
        if (resp.status === 'error') {
          throw new Error(resp.message || 'Auto-update failed');
        }

        autoProgressText.textContent = 'Restarting daemon...';
        window.showToast('Firmware downloaded & replaced! Waiting for restart...', 'info');

        const versionData = await API.waitForReconnect(60000, 2000, oldVer);
        if (oldVer && versionData.version === oldVer) {
          window.showToast(`⚠️ Device reconnected, but version is still v${versionData.version}. (Check /tmp/arcadematrix_ota.log)`, 'warning');
        } else {
          window.showToast(`✅ Firmware successfully updated to v${versionData.version}!`, 'success');
        }
        loadVersion();
        window.runSilentOtaAutoCheck?.(true);
        if (onlineCard) onlineCard.style.display = 'none';
      } catch (err) {
        window.showToast(`❌ Automatic update failed: ${err.message || err.status}`, 'error');
      } finally {
        btnCheck.disabled = false;
        btnAutoInstall.disabled = false;
        autoProgress.style.display = 'none';
      }
    });
  }

  // --- 2. Manual Offline OTA File Upload ---
  btnUpdate.addEventListener('click', async () => {
    if (!selectedOtaFile) return;

    if (!confirm('⚠️ This will replace the running firmware binary and restart the device. Continue?')) {
      return;
    }

    btnUpdate.disabled = true;
    progressContainer.style.display = 'block';
    progressFill.style.width = '0%';
    progressText.textContent = '0%';

    try {
      const oldVersionData = await API.getVersion().catch(() => null);
      const oldVer = oldVersionData?.version || '';

      window.showToast('Uploading firmware binary...', 'info');
      await API.uploadFirmware(selectedOtaFile, (percent) => {
        progressFill.style.width = `${percent}%`;
        progressText.textContent = `${percent}%`;
      });

      progressText.textContent = 'Restarting daemon...';
      window.showToast('Firmware uploaded! Waiting for daemon to restart...', 'info');

      const versionData = await API.waitForReconnect(60000, 2000, oldVer);
      if (oldVer && versionData.version === oldVer) {
        window.showToast(`⚠️ Device reconnected, but version is still v${versionData.version}. (Check /tmp/arcadematrix_ota.log)`, 'warning');
      } else {
        window.showToast(`✅ Firmware successfully updated to v${versionData.version}!`, 'success');
      }
      loadVersion();
      window.runSilentOtaAutoCheck?.(true);
    } catch (err) {
      window.showToast(`❌ Update failed: ${err.message || err.status}`, 'error');
    } finally {
      btnUpdate.disabled = false;
      progressContainer.style.display = 'none';
    }
  });
}

function initMessagePage() {
  const btnSend = document.getElementById('btn-send-message');
  if (!btnSend) return;

  btnSend.addEventListener('click', async () => {
    const textEl = document.getElementById('msg-input');
    const text = textEl ? textEl.value.trim() : '';
    if (!text) {
      window.showToast(t('msg_empty_error', 'Please enter a message to display'), 'error');
      return;
    }

    const color = document.getElementById('msg-color')?.value || '#ffffff';
    const size = parseInt(document.getElementById('msg-size')?.value, 10) || 1;
    const direction = document.getElementById('msg-direction')?.value || 'rtl';
    const speed = parseInt(document.getElementById('msg-speed')?.value, 10) || 30;
    const timeout = parseInt(document.getElementById('msg-timeout')?.value, 10) || 10;

    btnSend.disabled = true;
    try {
      await API.post('/api/message', {
        text,
        color,
        size,
        direction,
        speed,
        timeout,
      });
      window.showToast(t('msg_sent_toast', 'Message sent to matrix!'), 'success');
    } catch (e) {
      window.showToast(t('msg_error_toast', 'Failed to send message to matrix'), 'error');
    } finally {
      btnSend.disabled = false;
    }
  });
}

function initFighterOverlay() {
  const enabledEl = document.getElementById('fighter-enabled');
  const intervalEl = document.getElementById('fighter-interval');
  const speedEl = document.getElementById('fighter-speed');
  const valSpeedEl = document.getElementById('val-fighter-speed');
  const saveBtn = document.getElementById('btn-save-fighter');

  if (!enabledEl || !intervalEl || !saveBtn) return;

  if (speedEl && valSpeedEl && !speedEl._boundInput) {
    speedEl._boundInput = true;
    speedEl.addEventListener('input', (e) => {
      valSpeedEl.textContent = e.target.value;
    });
  }

  // Load current values from the canonical system config.
  (async () => {
    try {
      const cfg = await API.get('/api/system');
      const sys = cfg.system || {};
      if (typeof sys.idle_fighter_enabled === 'boolean') {
        enabledEl.checked = sys.idle_fighter_enabled;
      }
      if (typeof sys.idle_fighter_interval === 'number') {
        intervalEl.value = sys.idle_fighter_interval;
      }
      if (typeof sys.idle_fighter_speed === 'number' && speedEl) {
        speedEl.value = sys.idle_fighter_speed;
        if (valSpeedEl) valSpeedEl.textContent = String(sys.idle_fighter_speed);
      }
    } catch (e) {
      console.error('Failed to load fighter settings', e);
    }
  })();

  saveBtn.addEventListener('click', async () => {
    try {
      await API.post('/api/system', {
        idle_fighter_enabled: enabledEl.checked,
        idle_fighter_interval: parseInt(intervalEl.value) || 1,
        idle_fighter_speed: parseInt(speedEl?.value) || 100,
      });
      window.showToast('Fighter overlay settings saved!', 'success');
    } catch (e) {
      window.showToast('Failed to save fighter settings', 'error');
    }
  });
}

function initNetworkSettings() {
  const btnSaveWifi = document.getElementById('btn-save-wifi');
  if (btnSaveWifi) {
    btnSaveWifi.addEventListener('click', async () => {
      const ssid = document.getElementById('hw-wifi-ssid').value;
      const pass = document.getElementById('hw-wifi-pass').value;
      if (!ssid || !pass) {
        window.showToast('Please enter both SSID and Password', 'error');
        return;
      }
      btnSaveWifi.disabled = true;
      btnSaveWifi.textContent = 'Connecting...';
      try {
        await API.postAuth('/api/wifi', { ssid, password: pass });
        window.showToast('Connected to Wi-Fi!', 'success');
      } catch (e) {
        window.showToast('Failed to connect to Wi-Fi', 'error');
      } finally {
        btnSaveWifi.disabled = false;
        btnSaveWifi.textContent = 'Connect Wi-Fi';
      }
    });
  }

  const btnInstallMqtt = document.getElementById('btn-install-mqtt');
  if (btnInstallMqtt) {
    const cbCustomAuth = document.getElementById('hw-mqtt-custom-auth');
    const authFields = document.getElementById('mqtt-custom-auth-fields');
    if (cbCustomAuth && authFields) {
      cbCustomAuth.addEventListener('change', () => {
        authFields.style.display = cbCustomAuth.checked ? 'grid' : 'none';
      });
    }

    const targetOsSelect = document.getElementById('hw-mqtt-target-os');
    if (targetOsSelect) {
      targetOsSelect.addEventListener('change', () => {
        const osVal = targetOsSelect.value;
        const userInput = document.getElementById('hw-mqtt-ssh-user');
        const passInput = document.getElementById('hw-mqtt-ssh-pass');
        if (osVal === 'retropie') {
          if (userInput) userInput.placeholder = 'pi';
          if (passInput) passInput.placeholder = 'raspberry';
        } else if (osVal === 'batocera') {
          if (userInput) userInput.placeholder = 'root';
          if (passInput) passInput.placeholder = 'linux';
        } else {
          if (userInput) userInput.placeholder = 'root';
          if (passInput) passInput.placeholder = 'recalboxroot';
        }
      });
    }

    btnInstallMqtt.addEventListener('click', async () => {
      const ip = document.getElementById('hw-mqtt-ip').value;
      if (!ip) {
        window.showToast('Please enter Console IP Address', 'error');
        return;
      }
      
      const os = targetOsSelect ? targetOsSelect.value : 'auto';
      let user = null;
      let pass = null;
      if (cbCustomAuth && cbCustomAuth.checked) {
        user = document.getElementById('hw-mqtt-ssh-user').value || (os === 'retropie' ? 'pi' : 'root');
        pass = document.getElementById('hw-mqtt-ssh-pass').value;
      }

      btnInstallMqtt.disabled = true;
      btnInstallMqtt.textContent = 'Installing...';
      try {
        await API.postAuth('/api/mqtt/install', { ip, os, user, pass });
        window.showToast('MQTT Sync Script Installed!', 'success');
      } catch (e) {
        window.showToast('Failed to install script', 'error');
      } finally {
        btnInstallMqtt.disabled = false;
        btnInstallMqtt.textContent = 'Install via SSH';
      }
    });

    const btnCheckLogs = document.getElementById('btn-check-logs');
    if (btnCheckLogs) {
      btnCheckLogs.addEventListener('click', async () => {
        const ip = document.getElementById('hw-mqtt-ip').value;
        if (!ip) {
          window.showToast('Please enter Console IP Address', 'error');
          return;
        }

        const os = targetOsSelect ? targetOsSelect.value : 'auto';
        let user = null;
        let pass = null;
        if (cbCustomAuth && cbCustomAuth.checked) {
          user = document.getElementById('hw-mqtt-ssh-user').value || (os === 'retropie' ? 'pi' : 'root');
          pass = document.getElementById('hw-mqtt-ssh-pass').value;
        }

        btnCheckLogs.disabled = true;
        btnCheckLogs.textContent = 'Checking...';
        const logOutput = document.getElementById('ssh-log-output');
        if (logOutput) {
          logOutput.style.display = 'block';
          logOutput.textContent = 'Fetching logs from ' + ip + '...';
        }
        
        try {
          const res = await API.postAuth('/api/mqtt/logs', { ip, os, user, pass });
          if (logOutput) {
            logOutput.textContent = res.logs || 'No logs returned.';
          }
          window.showToast('Logs retrieved!', 'success');
        } catch (e) {
          if (logOutput) {
            logOutput.textContent = 'Failed to fetch logs: ' + (e.message || e.status || '');
          }
          window.showToast('Failed to fetch logs', 'error');
        } finally {
          btnCheckLogs.disabled = false;
          btnCheckLogs.textContent = 'Check Logs';
        }
      });
    }
  }

  const updateFrontendSyncShowcaseVisibility = () => {
    const igEnEl = document.getElementById('hw-mqtt-ingame-showcase');
    const cycleEl = document.getElementById('hw-mqtt-cycle-mode');
    const cardSrcEl = document.getElementById('hw-mqtt-card-source');
    const igBox = document.getElementById('group-fsync-ingame-options');
    const intervalBox = document.getElementById('group-fsync-marquee-interval');
    const customCardBox = document.getElementById('group-fsync-custom-card');

    const igEnabled = !igEnEl || igEnEl.value === 'true';
    if (igBox) igBox.style.display = igEnabled ? 'block' : 'none';
    if (intervalBox) {
      intervalBox.style.display = (!cycleEl || cycleEl.value === 'alternating') ? 'block' : 'none';
    }
    if (customCardBox) {
      customCardBox.style.display = (cardSrcEl && cardSrcEl.value === 'custom') ? 'block' : 'none';
    }
  };
  window.updateFrontendSyncShowcaseVisibility = updateFrontendSyncShowcaseVisibility;

  ['hw-mqtt-ingame-showcase', 'hw-mqtt-cycle-mode', 'hw-mqtt-card-source'].forEach((id) => {
    const el = document.getElementById(id);
    if (el) el.addEventListener('change', updateFrontendSyncShowcaseVisibility);
  });

  const btnEvictShowcaseCache = document.getElementById('btn-evict-showcase-cache');
  if (btnEvictShowcaseCache) {
    btnEvictShowcaseCache.addEventListener('click', async () => {
      btnEvictShowcaseCache.disabled = true;
      try {
        const res = await API.postAuth('/api/showcase/cache/evict', {});
        const cnt = res && typeof res.evicted_entries === 'number' ? res.evicted_entries : 0;
        window.showToast(
          `${t('fsync_cache_evicted', 'Showcase conversion cache evicted')} (${cnt})`,
          'success'
        );
      } catch (e) {
        window.showToast(
          t('fsync_cache_evict_failed', 'Failed to evict Showcase cache (verify Showcase is reachable)'),
          'error'
        );
      } finally {
        btnEvictShowcaseCache.disabled = false;
      }
    });
  }

  const btnSaveMqtt = document.getElementById('btn-save-mqtt');
  if (btnSaveMqtt) {
    btnSaveMqtt.addEventListener('click', async () => {
      const base = (window.__sysConfig && window.__sysConfig.mqtt) ? { ...window.__sysConfig.mqtt } : {};
      const mqtt = {
        ...base,
        enabled: document.getElementById('hw-mqtt-enable').value === '1',
        allow_overlay: document.getElementById('hw-mqtt-overlay').value === '1',
        broker: document.getElementById('hw-mqtt-broker').value,
        port: parseInt(document.getElementById('hw-mqtt-port').value, 10) || 1883,
        user: document.getElementById('hw-mqtt-user').value,
        pass: document.getElementById('hw-mqtt-pass').value,
        use_showcase_broker: document.getElementById('hw-mqtt-use-showcase-broker')?.value !== 'false',
        ingame_showcase_enabled: document.getElementById('hw-mqtt-ingame-showcase')?.value !== 'false',
        ingame_save_to_sd: document.getElementById('hw-mqtt-ingame-save-sd')?.value === 'true',
        ingame_override_existing: document.getElementById('hw-mqtt-ingame-override')?.value === 'true',
        ingame_cycle_mode: document.getElementById('hw-mqtt-cycle-mode')?.value || 'alternating',
        ingame_marquee_interval_sec: Math.max(5, parseInt(document.getElementById('hw-mqtt-marquee-interval')?.value, 10) || 45),
        card_style_source: document.getElementById('hw-mqtt-card-source')?.value || 'showcase_profile',
        include_card_intro: document.getElementById('hw-mqtt-card-intro')?.value !== 'false',
        card_layout: document.getElementById('hw-mqtt-card-layout')?.value || 'classic_split',
        card_theme: document.getElementById('hw-mqtt-card-theme')?.value || 'tinted',
        include_poster: document.getElementById('hw-mqtt-include-poster')?.value !== 'false',
        include_synopsis: document.getElementById('hw-mqtt-include-synopsis')?.value !== 'false',
        text_scroll_speed: String(Math.max(1, Math.min(10, parseInt(document.getElementById('hw-mqtt-scroll-speed')?.value, 10) || 4))),
        jacket_panorama: document.getElementById('hw-mqtt-jacket-pano')?.value !== 'false',
        marquee_panorama: document.getElementById('hw-mqtt-marquee-pano')?.value === 'true',
        snapshot_panorama_count: Math.max(0, Math.min(5, parseInt(document.getElementById('hw-mqtt-snap-pano')?.value, 10) || 0)),
        include_video: document.getElementById('hw-mqtt-include-video')?.value !== 'false',
        video_max_duration_s: Math.max(2, Math.min(120, parseInt(document.getElementById('hw-mqtt-video-duration')?.value, 10) || 12)),
        video_fps: Math.max(6, Math.min(60, parseInt(document.getElementById('hw-mqtt-video-fps')?.value, 10) || 15)),
        video_mode: document.getElementById('hw-mqtt-video-mode')?.value || 'auto_action',
        color_boost: document.getElementById('hw-mqtt-color-boost')?.value || 'auto',
        sync_show_hiscores: document.getElementById('hw-mqtt-sync-show-hiscores')?.value !== 'false',
        sync_show_ra: document.getElementById('hw-mqtt-sync-show-ra')?.value !== 'false',
        sync_celebrate_events: document.getElementById('hw-mqtt-sync-celebrate-events')?.value !== 'false',
        sync_card_duration_sec: Math.max(5, Math.min(20, parseInt(document.getElementById('hw-mqtt-sync-card-duration')?.value, 10) || 8)),
        ra_web_api_key: document.getElementById('hw-mqtt-ra-web-api-key')?.value || '',
        auto_sync_console_power: document.getElementById('hw-mqtt-auto-power')?.value === 'true',
        console_host: (document.getElementById('hw-mqtt-console-host')?.value || document.getElementById('hw-mqtt-ip')?.value || '').trim(),
      };
      try {
        const res = await API.post('/api/system', { mqtt });
        if (window.__sysConfig) window.__sysConfig.mqtt = mqtt;
        if (window.syncQuickMqttUi) window.syncQuickMqttUi(mqtt.enabled);
        if (res && res.status === 'rebooting') {
          window.showToast('MQTT Settings Saved! Restarting...', 'info');
        } else {
          window.showToast('MQTT Settings Saved!', 'success');
        }
      } catch (e) {
        window.showToast('Failed to save MQTT Settings', 'error');
      }
    });
  }

  const btnSaveDataMqtt = document.getElementById('btn-save-data-mqtt');
  if (btnSaveDataMqtt) {
    btnSaveDataMqtt.addEventListener('click', async () => {
      const data_mqtt = {
        broker: document.getElementById('hw-data-mqtt-broker').value.trim(),
        port: parseInt(document.getElementById('hw-data-mqtt-port').value, 10) || 1883,
        user: document.getElementById('hw-data-mqtt-user').value,
        pass: document.getElementById('hw-data-mqtt-pass').value,
      };
      try {
        await API.post('/api/system', { data_mqtt });
        if (window.__sysConfig) window.__sysConfig.data_mqtt = data_mqtt;
        window.showToast('MQTT Data Saved!', 'success');
      } catch (e) {
        window.showToast('Failed to save MQTT Data', 'error');
      }
    });
  }

  const updateShowcaseBrokerVisibility = () => {
    const useBrokerEl = document.getElementById('hw-showcase-use-broker');
    const sourceEl = document.getElementById('hw-showcase-broker-source');
    const extGroup = document.getElementById('group-showcase-external-broker');
    const customGroup = document.getElementById('group-showcase-custom-url');
    const useEmbedded = !useBrokerEl || useBrokerEl.value === 'true';
    if (extGroup) extGroup.style.display = useEmbedded ? 'none' : 'grid';
    if (customGroup) {
      customGroup.style.display = (!useEmbedded && sourceEl && sourceEl.value === 'custom') ? 'block' : 'none';
    }
  };
  window.updateShowcaseBrokerVisibility = updateShowcaseBrokerVisibility;

  const selUseBroker = document.getElementById('hw-showcase-use-broker');
  const selBrokerSource = document.getElementById('hw-showcase-broker-source');
  if (selUseBroker) selUseBroker.addEventListener('change', updateShowcaseBrokerVisibility);
  if (selBrokerSource) selBrokerSource.addEventListener('change', updateShowcaseBrokerVisibility);

  const normalizeMdnsEndpointUrl = (raw, migrateLegacy = true) => {
    let s = String(raw || '').trim().replace(/\/+$/, '');
    if (!s) return '';
    const low = s.toLowerCase();
    if (migrateLegacy && (
      low === 'http://192.168.1.50:8000' ||
      low === 'http://127.0.0.1:8080' ||
      low === 'http://dmdmediashowcase:8080' ||
      low === 'http://dmdmediashowcase.local:8080' ||
      low === 'http://dmdmediashowcase:8890' ||
      low === 'http://dmdmediashowcase' ||
      low === 'dmdmediashowcase:8890' ||
      low === 'dmdmediashowcase'
    )) {
      return 'http://dmdmediashowcase.local:8890';
    }
    let schemePrefix = '';
    let rest = s;
    const schemeIdx = s.indexOf('://');
    if (schemeIdx > 0) {
      schemePrefix = s.slice(0, schemeIdx + 3);
      rest = s.slice(schemeIdx + 3);
    }
    let auth = rest;
    let pathSuffix = '';
    const slashIdx = rest.indexOf('/');
    if (slashIdx >= 0) {
      auth = rest.slice(0, slashIdx);
      pathSuffix = rest.slice(slashIdx);
    }
    let host = auth;
    let portSuffix = '';
    const closeBracket = auth.lastIndexOf(']');
    const colonIdx = auth.lastIndexOf(':');
    if (colonIdx > 0 && colonIdx > closeBracket) {
      host = auth.slice(0, colonIdx);
      portSuffix = auth.slice(colonIdx);
    }
    const hostLow = host.toLowerCase();
    if (host && !host.includes('.') && !host.includes(':') && hostLow !== 'localhost' && hostLow !== 'auto') {
      host = `${host}.local`;
      return `${schemePrefix}${host}${portSuffix}${pathSuffix}`;
    }
    return s;
  };
  const normalizeShowcaseMdnsUrl = (raw, fallback = 'http://dmdmediashowcase.local:8890') => {
    let norm = normalizeMdnsEndpointUrl(raw, true) || fallback;
    if (!norm.startsWith('http://') && !norm.startsWith('https://')) {
      norm = 'http://' + norm;
    }
    return norm;
  };
  window.normalizeMdnsEndpointUrl = normalizeMdnsEndpointUrl;
  window.normalizeShowcaseMdnsUrl = normalizeShowcaseMdnsUrl;

  const checkShowcaseStatus = async (forceProbe = false) => {
    const badge = document.getElementById('showcase-comm-badge');
    const enEl = document.getElementById('hw-showcase-enabled');
    const urlEl = document.getElementById('hw-showcase-server-url');
    if (!badge) return;
    const enabled = enEl ? enEl.value === 'true' : !!(window.__sysConfig?.showcase?.enabled);
    const url = normalizeShowcaseMdnsUrl(urlEl ? urlEl.value : (window.__sysConfig?.showcase?.server_url || 'http://dmdmediashowcase.local:8890'));
    if (urlEl && urlEl.value.trim() && urlEl.value.trim() !== url) {
      urlEl.value = url;
    }
    if (!enabled && !forceProbe) {
      badge.textContent = t('showcase_status_disabled', '⚪ Disabled');
      badge.style.background = 'rgba(255,255,255,0.08)';
      badge.style.color = '#b0bec5';
      badge.style.borderColor = 'rgba(255,255,255,0.15)';
      return;
    }
    badge.textContent = t('showcase_status_checking', '⏳ Checking...');
    badge.style.background = 'rgba(255, 193, 7, 0.15)';
    badge.style.color = '#ffd54f';
    badge.style.borderColor = 'rgba(255, 193, 7, 0.35)';
    try {
      const qs = `?url=${encodeURIComponent(url)}&enabled=${enabled ? 'true' : 'false'}${forceProbe ? '&force=true' : ''}`;
      const res = await API.get(`/api/showcase/status${qs}`);
      if (res && res.online) {
        if (res.resolved_url) {
          window.__showcaseResolvedUrl = res.resolved_url;
        }
        const ver = res.version ? `v${res.version}` : '';
        const resolvedHost = (res.resolved_url && res.resolved_url !== url)
          ? res.resolved_url.replace(/^https?:\/\//i, '')
          : '';
        const meta = [ver, resolvedHost].filter(Boolean).join(' • ');
        badge.textContent = `${t('showcase_status_ok', '🟢 Communication OK')}${meta ? ` (${meta})` : ''}`;
        badge.style.background = 'rgba(0, 230, 118, 0.15)';
        badge.style.color = '#00e676';
        badge.style.borderColor = 'rgba(0, 230, 118, 0.4)';
      } else {
        badge.textContent = t('showcase_status_offline', '🔴 Unreachable');
        badge.style.background = 'rgba(255, 82, 82, 0.15)';
        badge.style.color = '#ff5252';
        badge.style.borderColor = 'rgba(255, 82, 82, 0.4)';
      }
    } catch (_) {
      badge.textContent = t('showcase_status_offline', '🔴 Unreachable');
      badge.style.background = 'rgba(255, 82, 82, 0.15)';
      badge.style.color = '#ff5252';
      badge.style.borderColor = 'rgba(255, 82, 82, 0.4)';
    }
  };
  window.checkShowcaseStatus = checkShowcaseStatus;

  const selShowcaseEnabled = document.getElementById('hw-showcase-enabled');
  if (selShowcaseEnabled) {
    selShowcaseEnabled.addEventListener('change', () => {
      checkShowcaseStatus(selShowcaseEnabled.value === 'true');
    });
  }
  const btnTestShowcase = document.getElementById('btn-test-showcase-conn');
  if (btnTestShowcase) {
    btnTestShowcase.addEventListener('click', () => checkShowcaseStatus(true));
  }

  const btnSaveShowcase = document.getElementById('btn-save-showcase');
  if (btnSaveShowcase) {
    btnSaveShowcase.addEventListener('click', async () => {
      const enabled = document.getElementById('hw-showcase-enabled')?.value === 'true';
      const urlInputEl = document.getElementById('hw-showcase-server-url');
      const customUrlEl = document.getElementById('hw-showcase-custom-url');
      const server_url = window.normalizeShowcaseMdnsUrl(urlInputEl ? urlInputEl.value : '');
      const mqtt_custom_url = window.normalizeMdnsEndpointUrl(customUrlEl ? customUrlEl.value : '', false);
      if (urlInputEl) urlInputEl.value = server_url;
      if (customUrlEl && mqtt_custom_url) customUrlEl.value = mqtt_custom_url;
      const showcase = {
        enabled,
        server_url,
        transport_mode: document.getElementById('hw-showcase-transport-mode').value,
        use_showcase_broker: document.getElementById('hw-showcase-use-broker').value === 'true',
        mqtt_broker_source: document.getElementById('hw-showcase-broker-source').value,
        mqtt_custom_url,
      };
      try {
        await API.post('/api/system', { showcase });
        if (window.__sysConfig) window.__sysConfig.showcase = showcase;
        window.showToast(t('showcase_saved', 'Showcase settings saved successfully!'), 'success');
        await checkShowcaseStatus(false);
      } catch (e) {
        window.showToast(t('showcase_save_failed', 'Failed to save Showcase settings'), 'error');
      }
    });
  }

  const btnSaveApi = document.getElementById('btn-save-api');
  if (btnSaveApi) {
    btnSaveApi.addEventListener('click', async () => {
      const api_auth_enabled = document.getElementById('hw-api-auth').value === 'true';
      const api_token = document.getElementById('hw-api-token').value.trim();
      try {
        if (api_token && api_token !== '••••••••') {
          localStorage.setItem('api_token', api_token);
        }
        await API.post('/api/system', { api_auth_enabled, api_token });
        window.showToast('API Auth Settings Saved!', 'success');
      } catch (e) {
        window.showToast('Failed to save API Auth Settings', 'error');
      }
    });
  }
}

async function initSettings() {
  // Load current settings (canonical nested model straight from config.json).
  try {
    const cfg = await API.get('/api/system');
    window.__sysConfig = cfg; // keep the full config to merge on save
    const sys = cfg.system || {};
    const matrix = cfg.matrix || {};
    const mqtt = cfg.mqtt || {};

    const setVal = (id, v) => { const el = document.getElementById(id); if (el && v !== undefined && v !== null) el.value = v; };
    const setChk = (id, v) => { const el = document.getElementById(id); if (el && v !== undefined && v !== null) el.checked = !!v; };

    if (sys.lang) {
      const ls = document.getElementById('lang-selector');
      if (ls) ls.value = sys.lang;
      setLanguage(sys.lang);
    }

    // Dashboard brightness (0-100) is the live daytime brightness (day_brightness).
    const sliderBright = document.getElementById('slider-brightness');
    if (sliderBright) {
      const bright = sys.day_brightness ?? 100;
      sliderBright.value = bright;
      const valEl = document.getElementById('val-brightness');
      if (valEl) valEl.textContent = bright;
      sliderBright.addEventListener('input', (e) => {
        const v = document.getElementById('val-brightness');
        if (v) v.textContent = e.target.value;
      });
      sliderBright.addEventListener('change', async (e) => {
        await API.post('/api/system', { brightness_limit: parseInt(e.target.value) });
        window.showToast('Brightness updated', 'info');
      });
    }

    // Night Mode
    setChk('cfg-night-mode-enabled', sys.night_mode_enabled);
    setVal('cfg-turn-off-at', sys.turn_off_at || '23:00');
    setVal('cfg-wake-up-at', sys.wake_up_at || '07:00');
    const sliderNightBright = document.getElementById('cfg-night-brightness');
    if (sliderNightBright) {
      const nb = (sys.night_brightness !== undefined) ? sys.night_brightness : 10;
      sliderNightBright.value = nb;
      const v = document.getElementById('night-brightness-val');
      if (v) v.textContent = nb + '%';
      sliderNightBright.addEventListener('input', (e) => {
        const val = document.getElementById('night-brightness-val');
        if (val) val.textContent = e.target.value + '%';
      });
    }

    // Populate Timezone dropdown in General settings tab
    const selTz = document.getElementById('sys-timezone');
    if (selTz && selTz.options.length === 0) {
      GLOBAL_TIMEZONES.filter(tz => tz.value !== 'system').forEach(tz => {
        const opt = document.createElement('option');
        opt.value = tz.value;
        opt.textContent = tz.label;
        selTz.appendChild(opt);
      });
    }

    // General / Regional Preferences
    setVal('sys-timezone', sys.timezone || 'CET-1CEST,M3.5.0,M10.5.0/3');
    setVal('sys-lang', sys.lang || 'en');
    setVal('sys-format-24h', sys.format_24h !== undefined ? String(sys.format_24h) : 'true');
    setVal('sys-unit', sys.temp_unit || 'C');
    setChk('sys-idle-fighter-enabled', sys.idle_fighter_enabled ?? false);
    setVal('sys-idle-fighter-interval', sys.idle_fighter_interval || 10);
    setVal('sys-idle-fighter-speed', sys.idle_fighter_speed || 100);

    const sysFighterSpeedEl = document.getElementById('sys-idle-fighter-speed');
    const valSysFighterSpeed = document.getElementById('val-sys-fighter-speed');
    if (valSysFighterSpeed) valSysFighterSpeed.textContent = String(sys.idle_fighter_speed || 100);
    if (sysFighterSpeedEl && valSysFighterSpeed && !sysFighterSpeedEl._boundInput) {
      sysFighterSpeedEl._boundInput = true;
      sysFighterSpeedEl.addEventListener('input', (e) => {
        valSysFighterSpeed.textContent = e.target.value;
      });
    }

    const sysLangEl = document.getElementById('sys-lang');
    if (sysLangEl && !sysLangEl._boundChange) {
      sysLangEl._boundChange = true;
      sysLangEl.addEventListener('change', (e) => {
        setLanguage(e.target.value);
      });
    }

    // Screen Orientation & Transitions (General preferences)
    setVal('sys-screen-rotation', matrix.rotation ?? 0);
    setVal('sys-rotation-transition', matrix.transition_effect || 'vortex');
    setVal('sys-slot-transition', matrix.slot_transition || 'none');
    setVal('sys-slot-transition-duration', matrix.slot_transition_duration_ms || 500);
    setVal('sys-transition-duration', matrix.transition_duration_ms || 400);

    // Raspberry Pi Matrix Hardware (pure RPi HUB75 configuration)
    setVal('hw-rows', matrix.height || 32);
    setVal('hw-cols', matrix.width || 64);
    setVal('hw-chain', matrix.chain_length || 1);
    setVal('hw-parallel', matrix.parallel ?? 1);
    setVal('hw-driver-chip', matrix.driver_chip || 'SHIFTREG');
    setVal('hw-mapping', matrix.mapping || 'regular');
    setVal('hw-rgb', matrix.rgb_sequence || 'RGB');
    setVal('hw-row-addr-type', matrix.row_address_mode ?? 0);
    setVal('hw-multiplexing', matrix.multiplexing ?? 0);
    setVal('hw-slowdown', matrix.slowdown ?? 2);
    setVal('hw-pwm-bits', matrix.pwm_bits ?? 11);
    setVal('hw-pwm-lsb', matrix.pwm_lsb_nanoseconds ?? 130);
    setVal('hw-limit-refresh', matrix.limit_refresh_rate_hz ?? 0);
    setChk('hw-disable-pulsing', matrix.disable_hardware_pulsing ?? false);
    setVal('hw-pixel-mapper', matrix.pixel_mapper || '');
    const normUiScale = String(matrix.ui_scale ?? 'auto').trim().toLowerCase().replace(/x$/, '');
    setVal('hw-ui-scale', ['1', '2', '3', '4'].includes(normUiScale) ? normUiScale : 'auto');
    setVal('hw-render-pipeline', matrix.render_pipeline || 'canvas_single');

    // MQTT (nested mqtt.*)
    setVal('hw-mqtt-enable', mqtt.enabled ? '1' : '0');
    if (window.syncQuickMqttUi) window.syncQuickMqttUi(!!mqtt.enabled);
    setVal('hw-mqtt-overlay', mqtt.allow_overlay ? '1' : '0');
    setVal('hw-mqtt-broker', mqtt.broker);
    setVal('hw-mqtt-port', mqtt.port);
    setVal('hw-mqtt-user', mqtt.user || '');
    setVal('hw-mqtt-pass', mqtt.pass || '');
    setVal('hw-mqtt-use-showcase-broker', mqtt.use_showcase_broker !== false ? 'true' : 'false');
    setVal('hw-mqtt-ingame-showcase', mqtt.ingame_showcase_enabled !== false ? 'true' : 'false');
    setVal('hw-mqtt-ingame-save-sd', mqtt.ingame_save_to_sd ? 'true' : 'false');
    setVal('hw-mqtt-ingame-override', mqtt.ingame_override_existing ? 'true' : 'false');
    const overrideSelEl = document.getElementById('hw-mqtt-ingame-override');
    if (overrideSelEl && !overrideSelEl._boundAutoSave) {
      overrideSelEl._boundAutoSave = true;
      overrideSelEl.addEventListener('change', (ev) => {
        if (ev.target.value === 'true') {
          setVal('hw-mqtt-ingame-save-sd', 'true');
        }
      });
    }
    setVal('hw-mqtt-cycle-mode', mqtt.ingame_cycle_mode || 'alternating');
    setVal('hw-mqtt-marquee-interval', mqtt.ingame_marquee_interval_sec ?? 45);
    setVal('hw-mqtt-card-source', mqtt.card_style_source || 'showcase_profile');
    setVal('hw-mqtt-card-intro', mqtt.include_card_intro !== false ? 'true' : 'false');
    setVal('hw-mqtt-card-layout', mqtt.card_layout || 'classic_split');
    const normTheme = (mqtt.card_theme === 'crt_amber') ? 'amber_dmd' : (mqtt.card_theme === 'dark_oled' ? 'pure_black' : (mqtt.card_theme || 'tinted'));
    setVal('hw-mqtt-card-theme', normTheme);
    setVal('hw-mqtt-include-poster', mqtt.include_poster !== false ? 'true' : 'false');
    setVal('hw-mqtt-include-synopsis', mqtt.include_synopsis !== false ? 'true' : 'false');
    const speedMap = { slow: '2', normal: '4', fast: '6', turbo: '10' };
    const rawSpd = String(mqtt.text_scroll_speed ?? '4').trim().toLowerCase();
    setVal('hw-mqtt-scroll-speed', speedMap[rawSpd] || String(Math.max(1, Math.min(10, parseInt(rawSpd, 10) || 4))));
    setVal('hw-mqtt-jacket-pano', mqtt.jacket_panorama !== false ? 'true' : 'false');
    setVal('hw-mqtt-marquee-pano', mqtt.marquee_panorama ? 'true' : 'false');
    setVal('hw-mqtt-snap-pano', mqtt.snapshot_panorama_count ?? 0);
    setVal('hw-mqtt-include-video', mqtt.include_video !== false ? 'true' : 'false');
    setVal('hw-mqtt-video-duration', mqtt.video_max_duration_s ?? 12);
    setVal('hw-mqtt-video-fps', String(Math.max(6, Math.min(60, parseInt(mqtt.video_fps ?? 15, 10) || 15))));
    setVal('hw-mqtt-video-mode', mqtt.video_mode || 'auto_action');
    setVal('hw-mqtt-color-boost', mqtt.color_boost || 'auto');
    setVal('hw-mqtt-sync-show-hiscores', mqtt.sync_show_hiscores !== false ? 'true' : 'false');
    setVal('hw-mqtt-sync-show-ra', mqtt.sync_show_ra !== false ? 'true' : 'false');
    setVal('hw-mqtt-sync-celebrate-events', mqtt.sync_celebrate_events !== false ? 'true' : 'false');
    setVal('hw-mqtt-sync-card-duration', mqtt.sync_card_duration_sec ?? 8);
    setVal('hw-mqtt-ra-web-api-key', mqtt.ra_web_api_key || '');
    setVal('hw-mqtt-auto-power', mqtt.auto_sync_console_power ? 'true' : 'false');
    setVal('hw-mqtt-console-host', mqtt.console_host || '');
    const sshIpEl = document.getElementById('hw-mqtt-ip');
    if (sshIpEl && !sshIpEl.value && mqtt.console_host) {
      sshIpEl.value = mqtt.console_host;
    }
    setChk('ota-auto-check-enabled', sys.ota_auto_check !== false);
    if (typeof window.updateFrontendSyncShowcaseVisibility === 'function') {
      window.updateFrontendSyncShowcaseVisibility();
    }
    if (typeof window.runSilentOtaAutoCheck === 'function') {
      window.runSilentOtaAutoCheck(false);
    }

    // Data MQTT (nested data_mqtt.*)
    const dataMqtt = cfg.data_mqtt || {};
    setVal('hw-data-mqtt-broker', dataMqtt.broker || '');
    setVal('hw-data-mqtt-port', dataMqtt.port ?? 1883);
    setVal('hw-data-mqtt-user', dataMqtt.user || '');
    setVal('hw-data-mqtt-pass', dataMqtt.pass || '');

    // DMD Media Showcase (nested showcase.*)
    const showcase = cfg.showcase || {};
    const normScUrl = typeof window.normalizeShowcaseMdnsUrl === 'function'
      ? window.normalizeShowcaseMdnsUrl(showcase.server_url)
      : (showcase.server_url || 'http://dmdmediashowcase.local:8890');
    const normCustomMqtt = typeof window.normalizeMdnsEndpointUrl === 'function'
      ? window.normalizeMdnsEndpointUrl(showcase.mqtt_custom_url || '', false)
      : (showcase.mqtt_custom_url || '');
    if (cfg.showcase) {
      cfg.showcase.server_url = normScUrl;
      cfg.showcase.mqtt_custom_url = normCustomMqtt;
    }
    setVal('hw-showcase-enabled', showcase.enabled ? 'true' : 'false');
    setVal('hw-showcase-server-url', normScUrl);
    setVal('hw-showcase-transport-mode', showcase.transport_mode || 'mqtt_udp');
    setVal('hw-showcase-use-broker', showcase.use_showcase_broker !== undefined ? (showcase.use_showcase_broker ? 'true' : 'false') : 'true');
    setVal('hw-showcase-broker-source', showcase.mqtt_broker_source || 'global');
    setVal('hw-showcase-custom-url', normCustomMqtt);
    if (typeof window.updateShowcaseBrokerVisibility === 'function') {
      window.updateShowcaseBrokerVisibility();
    }
    if (typeof window.checkShowcaseStatus === 'function') {
      window.checkShowcaseStatus(false);
    }

    // API auth (top-level)
    setVal('hw-api-auth', cfg.api_auth_enabled ? 'true' : 'false');
    setVal('hw-api-token', cfg.api_token || '');
    if (cfg.api_token && cfg.api_token !== '••••••••' && !localStorage.getItem('api_token')) {
      localStorage.setItem('api_token', cfg.api_token);
    }
  } catch (e) {
    console.error('Failed to load settings', e);
  }

  // Save General System Preferences (including real-time Screen Orientation & Transitions)
  const btnSaveGeneral = document.getElementById('btn-save-general');
  if (btnSaveGeneral && !btnSaveGeneral._boundClick) {
    btnSaveGeneral._boundClick = true;
    btnSaveGeneral.addEventListener('click', async () => {
      const timezone = document.getElementById('sys-timezone')?.value || 'CET-1CEST,M3.5.0,M10.5.0/3';
      const lang = document.getElementById('sys-lang')?.value || 'en';
      const format24h = document.getElementById('sys-format-24h')?.value === 'true';
      const tempUnit = document.getElementById('sys-unit')?.value || 'C';
      const idleFighterEnabled = document.getElementById('sys-idle-fighter-enabled')?.checked ?? false;
      const idleFighterInterval = parseInt(document.getElementById('sys-idle-fighter-interval')?.value) || 10;
      const idleFighterSpeed = parseInt(document.getElementById('sys-idle-fighter-speed')?.value) || 100;
      const rotation = parseInt(document.getElementById('sys-screen-rotation')?.value) || 0;
      const transitionEffect = document.getElementById('sys-rotation-transition')?.value || 'vortex';
      const transitionDuration = parseInt(document.getElementById('sys-transition-duration')?.value) || 400;
      const slotTransition = document.getElementById('sys-slot-transition')?.value || 'none';
      const slotTransitionDuration = parseInt(document.getElementById('sys-slot-transition-duration')?.value) || 500;

      try {
        await API.post('/api/system', {
          timezone,
          lang,
          format_24h: format24h,
          temp_unit: tempUnit,
          idle_fighter_enabled: idleFighterEnabled,
          idle_fighter_interval: idleFighterInterval,
          idle_fighter_speed: idleFighterSpeed,
          rotation,
          transition_effect: transitionEffect,
          transition_duration_ms: transitionDuration,
          slot_transition: slotTransition,
          slot_transition_duration_ms: slotTransitionDuration
        });
        if (window.__sysConfig && window.__sysConfig.matrix) {
          window.__sysConfig.matrix.rotation = rotation;
          window.__sysConfig.matrix.transition_effect = transitionEffect;
          window.__sysConfig.matrix.transition_duration_ms = transitionDuration;
          window.__sysConfig.matrix.slot_transition = slotTransition;
          window.__sysConfig.matrix.slot_transition_duration_ms = slotTransitionDuration;
        }
        window.invalidateCachedEndpoint?.('/api/themes');
        setLanguage(lang);
        window.showToast(t('system_prefs_saved', 'System preferences and display rotation saved in real-time!'), 'success');
      } catch (e) {
        window.showToast(t('system_prefs_error', 'Failed to save system preferences'), 'error');
      }
    });
  }

  // Save Night Mode settings
  const btnSaveNight = document.getElementById('btn-save-night');
  if (btnSaveNight) {
    btnSaveNight.addEventListener('click', async () => {
      const nightEnabled = document.getElementById('cfg-night-mode-enabled')?.checked || false;
      const turnOffAt = document.getElementById('cfg-turn-off-at')?.value || '23:00';
      const wakeUpAt = document.getElementById('cfg-wake-up-at')?.value || '07:00';
      const nightBright = parseInt(document.getElementById('cfg-night-brightness')?.value) || 0;

      try {
        await API.post('/api/system', {
          night_mode_enabled: nightEnabled,
          turn_off_at: turnOffAt,
          wake_up_at: wakeUpAt,
          night_brightness: nightBright
        });
        window.showToast('Night Mode settings saved!', 'success');
      } catch (e) {
        window.showToast('Failed to save Night Mode settings', 'error');
      }
    });
  }

  // Save Raspberry Pi Hardware settings (requires panel daemon restart for hardware bus/chip re-init)
  const btnSaveHw = document.getElementById('btn-save-hw');
  if (btnSaveHw && !btnSaveHw._boundClick) {
    btnSaveHw._boundClick = true;
    btnSaveHw.addEventListener('click', async () => {
      const base = (window.__sysConfig && window.__sysConfig.matrix) ? { ...window.__sysConfig.matrix } : {};
      const numOr = (id, d) => {
        const v = parseInt(document.getElementById(id)?.value, 10);
        return Number.isNaN(v) ? d : v;
      };
      const matrix = {
        ...base,
        height: numOr('hw-rows', 32),
        width: numOr('hw-cols', 64),
        chain_length: numOr('hw-chain', 1),
        parallel: numOr('hw-parallel', 1),
        driver_chip: document.getElementById('hw-driver-chip')?.value || 'SHIFTREG',
        mapping: document.getElementById('hw-mapping')?.value || 'regular',
        pixel_mapper: (document.getElementById('hw-pixel-mapper')?.value || '').trim(),
        rgb_sequence: document.getElementById('hw-rgb')?.value || 'RGB',
        row_address_mode: numOr('hw-row-addr-type', 0),
        multiplexing: numOr('hw-multiplexing', 0),
        slowdown: numOr('hw-slowdown', 2),
        pwm_bits: numOr('hw-pwm-bits', 11),
        pwm_lsb_nanoseconds: numOr('hw-pwm-lsb', 130),
        limit_refresh_rate_hz: numOr('hw-limit-refresh', 0),
        disable_hardware_pulsing: document.getElementById('hw-disable-pulsing')?.checked || false,
        render_pipeline: document.getElementById('hw-render-pipeline')?.value || 'canvas_single',
        ui_scale: document.getElementById('hw-ui-scale')?.value || 'auto',
      };

      try {
        const res = await API.post('/api/system', { matrix });
        if (window.__sysConfig) window.__sysConfig.matrix = matrix;
        window.invalidateCachedEndpoint?.('/api/themes');
        if (res && res.status === 'rebooting') {
          window.showToast('Hardware settings saved! The panel will restart to apply physical bus changes.', 'success');
        } else {
          window.showToast('Display settings saved and applied live!', 'success');
        }
      } catch (e) {
        window.showToast('Failed to save HW settings', 'error');
      }
    });
  }
}

// ============================================================================
// Vintage Arcade Signs Studio — Live HUB75 DMD Max-Priority Preemption & Sync
// ============================================================================
let _signsBound = false;
let _signsLiveTimer = null;
let _signsSyncPollTimer = null;
const _signsUiState = {
  catalog: [],
  selectedCat: 'all',
  searchQuery: '',
  pinned: false,
  carousel: false,
  selectedId: 'mikado_neon',
  resolvedId: 'mikado_neon',
  mode3d: 'auto',
  wheelPalette: 'auto',
  cubeFaces: [],
  fiberSpeed: 1.1,
  neonGlow: 1.05,
  speed3d: 1.0,
  depth3d: 1.0,
  gasFlicker: 0.20,
  ledBloom: 0.25,
  coreIntensity: 1.0,
  yawOffset: 0.0,
  pitchOffset: 0.0,
  doubleSided: false,
  layers: { body: true, box: true, neon: true, fiber: true, sweep: true }
};

function _collectSignsLivePayload(extra) {
  return Object.assign({
    mode3d: _signsUiState.mode3d,
    wheelPalette: _signsUiState.wheelPalette,
    doubleSided: Boolean(_signsUiState.doubleSided),
    cubeFaces: _signsUiState.cubeFaces.slice(0, 4),
    fiberSpeed: _signsUiState.fiberSpeed,
    neonGlow: _signsUiState.neonGlow,
    speed3d: _signsUiState.speed3d,
    depth3d: _signsUiState.depth3d,
    gasFlicker: _signsUiState.gasFlicker,
    ledBloom: _signsUiState.ledBloom,
    coreIntensity: _signsUiState.coreIntensity,
    yawOffset: _signsUiState.yawOffset,
    pitchOffset: _signsUiState.pitchOffset,
    layers: Object.assign({}, _signsUiState.layers)
  }, extra || {});
}

function _scheduleSignsLivePush(extra) {
  if (_signsLiveTimer) clearTimeout(_signsLiveTimer);
  _signsLiveTimer = setTimeout(async () => {
    _signsLiveTimer = null;
    try {
      await API.post('/api/signs/live', _collectSignsLivePayload(extra));
    } catch (err) {
      console.warn('[Signs] Live update failed:', err);
    }
  }, extra && (extra.ignite || extra._now) ? 0 : 70);
}

function _signEsc(s) {
  return String(s || '').replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
}

function _renderSignsCubeDock() {
  const dock = document.getElementById('signs-cube-dock');
  if (!dock) return;
  const S = _signsUiState;
  const n = S.cubeFaces.length;
  if (S.mode3d !== 'cube4' && n === 0) {
    dock.style.display = 'none';
    return;
  }
  dock.style.display = 'block';
  const lblOf = id => {
    const f = S.catalog.find(x => x.value === id);
    return (f && f.label) || id;
  };
  const hint = n === 0
    ? t('signs_cube_hint_auto', 'Click 🧊 on 1–4 signs (empty = Auto)')
    : (n < 4 ? t('signs_cube_hint_dup', 'Empty faces randomly duplicate selected signs') : '');
  const slots = [0, 1, 2, 3].map(i => {
    const slug = S.cubeFaces[i];
    if (slug) {
      return `<div style="display:flex;align-items:center;justify-content:space-between;gap:.3rem;padding:.38rem .5rem;border-radius:7px;background:rgba(0,229,255,.15);border:1px solid rgba(0,229,255,.55);min-width:0"><span style="font-size:.66rem;font-family:monospace;color:#00e5ff;flex-shrink:0">F${i + 1}</span><span style="font-size:.76rem;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex:1" title="${_signEsc(lblOf(slug))}">${_signEsc(lblOf(slug))}</span><button type="button" class="sign-cube-rm" data-rm="${_signEsc(slug)}" style="background:rgba(255,255,255,.12);border:0;color:#fff;border-radius:4px;width:20px;height:20px;line-height:18px;cursor:pointer;flex-shrink:0;padding:0;font-size:.8rem">×</button></div>`;
    }
    const isDup = n > 0;
    return `<div style="display:flex;align-items:center;gap:.35rem;padding:.38rem .5rem;border-radius:7px;border:1px dashed ${isDup ? 'rgba(168,85,247,.55);background:rgba(168,85,247,.08);color:#d8b4fe' : 'rgba(255,255,255,.18);background:rgba(255,255,255,.03);color:var(--text-muted)'};font-size:.73rem"><span style="font-size:.66rem;font-family:monospace;opacity:.8">F${i + 1}</span><span style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${isDup ? '🎲 ' + _signEsc(t('signs_cube_auto_dup', 'Auto-dup')) : 'Auto'}</span></div>`;
  }).join('');
  dock.innerHTML = `<div style="display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:.5rem"><div style="display:flex;align-items:center;flex-wrap:wrap;gap:.45rem;min-width:0"><strong style="font-size:.82rem">🧊 ${_signEsc(t('signs_cube_dock_title', '4-Face Cube'))}</strong><span style="font-size:.7rem;padding:1px 6px;border-radius:999px;background:rgba(0,229,255,.2);color:#00e5ff;font-family:monospace">${n}/4</span>${hint ? `<span style="font-size:.73rem;color:var(--text-muted)">${_signEsc(hint)}</span>` : ''}</div><div style="display:flex;align-items:center;gap:.35rem">${S.mode3d !== 'cube4' || !S.pinned ? `<button type="button" id="btn-signs-cube-launch" class="btn btn-primary btn-sm">${_signEsc(t('signs_cube_launch', '▶ Cube 4'))}</button>` : ''}${n > 0 ? `<button type="button" id="btn-signs-cube-clear" class="btn btn-secondary btn-sm">${_signEsc(t('signs_cube_clear', '↺ Auto'))}</button>` : ''}</div></div><div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(120px,1fr));gap:.45rem;margin-top:.55rem">${slots}</div>`;
  dock.querySelectorAll('.sign-cube-rm').forEach(b => b.addEventListener('click', () => _toggleSignCubeFace(b.getAttribute('data-rm'))));
  const clr = document.getElementById('btn-signs-cube-clear');
  if (clr) clr.addEventListener('click', () => {
    S.cubeFaces = [];
    _renderSignsCubeDock();
    _renderSignsCatalogGrid();
    if (S.pinned) _scheduleSignsLivePush({ _now: true });
  });
  const go = document.getElementById('btn-signs-cube-launch');
  if (go) go.addEventListener('click', async () => {
    S.mode3d = 'cube4';
    S.carousel = false;
    try {
      await API.post('/api/signs/preempt', _collectSignsLivePayload({
        id: S.cubeFaces[0] || S.selectedId || 'random',
        carousel: false
      }));
      S.pinned = true;
      _syncSignsDomFromState();
      _renderSignsCatalogGrid();
      window.showToast(t('signs_toast_pinned', 'Sign pinned in Max-Priority Preemption on DMD'), 'success');
    } catch (err) {
      window.showToast(err.message || 'Cube 4 failed', 'error');
    }
  });
}

function _toggleSignCubeFace(slug) {
  if (!slug) return;
  const S = _signsUiState;
  const idx = S.cubeFaces.indexOf(slug);
  if (idx >= 0) {
    S.cubeFaces.splice(idx, 1);
  } else {
    if (S.cubeFaces.length >= 4) {
      window.showToast(t('signs_cube_max4', 'Cube 4: max 4 signs'), 'warning');
      return;
    }
    S.cubeFaces.push(slug);
  }
  _renderSignsCubeDock();
  _renderSignsCatalogGrid();
  if (S.pinned) _scheduleSignsLivePush({ _now: true });
}

function _syncSignsDomFromState() {
  const badge = document.getElementById('signs-mode-badge');
  if (badge) {
    if (_signsUiState.pinned) {
      badge.textContent = t('signs_badge_preempt', '⚡ MAX PREEMPTION');
      badge.style.background = 'rgba(0, 229, 255, 0.2)';
      badge.style.color = '#00e5ff';
      badge.style.borderColor = 'rgba(0, 229, 255, 0.45)';
    } else {
      badge.textContent = t('signs_badge_idle', 'Playlist (Idle)');
      badge.style.background = '';
      badge.style.color = '';
      badge.style.borderColor = '';
    }
  }

  const pinBtn = document.getElementById('btn-signs-pin');
  if (pinBtn) {
    pinBtn.textContent = _signsUiState.pinned
      ? t('signs_btn_unpin', '🔓 Release (Resume Rotation)')
      : t('signs_btn_pin', '📌 Pin Sign (Max Priority)');
    pinBtn.className = _signsUiState.pinned ? 'btn btn-danger' : 'btn btn-primary';
  }

  const carBtn = document.getElementById('btn-signs-carousel');
  if (carBtn) {
    carBtn.textContent = _signsUiState.carousel
      ? t('signs_btn_carousel_on', '🔄 Carousel: ON')
      : t('signs_btn_carousel_off', '🔄 Carousel: OFF');
    carBtn.className = _signsUiState.carousel ? 'btn btn-primary' : 'btn btn-secondary';
  }

  document.querySelectorAll('.signs-m3d-btn').forEach(btn => {
    const active = btn.getAttribute('data-m3d') === _signsUiState.mode3d;
    btn.className = active ? 'btn btn-sm btn-primary signs-m3d-btn' : 'btn btn-sm btn-secondary signs-m3d-btn';
  });

  const dsBtn = document.getElementById('btn-signs-doublesided');
  if (dsBtn) {
    dsBtn.textContent = _signsUiState.doubleSided
      ? t('signs_btn_double_face', '🔄 Double Face')
      : t('signs_btn_single_face', '🔄 Single Face');
    dsBtn.className = _signsUiState.doubleSided ? 'btn btn-sm btn-primary' : 'btn btn-sm btn-secondary';
  }

  document.querySelectorAll('.signs-layer-chip').forEach(chip => {
    const key = chip.getAttribute('data-layer');
    const on = Boolean(_signsUiState.layers[key]);
    chip.className = on ? 'btn btn-sm btn-primary signs-layer-chip' : 'btn btn-sm btn-secondary signs-layer-chip';
    chip.style.opacity = on ? '1' : '0.55';
  });

  const setRng = (rngId, valId, val, fmtFn) => {
    const r = document.getElementById(rngId);
    const v = document.getElementById(valId);
    if (r) r.value = String(val);
    if (v) v.textContent = fmtFn(val);
  };
  setRng('signs-rng-fiber', 'signs-val-fiber', _signsUiState.fiberSpeed, x => `${Number(x).toFixed(2).replace(/0$/, '')}×`);
  setRng('signs-rng-neon', 'signs-val-neon', _signsUiState.neonGlow, x => `${Math.round(Number(x) * 100)}%`);
  setRng('signs-rng-speed3d', 'signs-val-speed3d', _signsUiState.speed3d, x => `${Number(x).toFixed(2).replace(/0$/, '')}×`);
  setRng('signs-rng-depth3d', 'signs-val-depth3d', _signsUiState.depth3d, x => `${Math.round(Number(x) * 100)}%`);
  setRng('signs-rng-flicker', 'signs-val-flicker', _signsUiState.gasFlicker, x => `${Math.round(Number(x) * 100)}%`);
  setRng('signs-rng-bloom', 'signs-val-bloom', _signsUiState.ledBloom, x => `${Math.round(Number(x) * 100)}%`);
  setRng('signs-rng-core', 'signs-val-core', _signsUiState.coreIntensity, x => `${Math.round(Number(x) * 100)}%`);
  setRng('signs-rng-yaw', 'signs-val-yaw', _signsUiState.yawOffset, x => `${Math.round(Number(x) * 180 / Math.PI)}°`);
  setRng('signs-rng-pitch', 'signs-val-pitch', _signsUiState.pitchOffset, x => `${Math.round(Number(x) * 180 / Math.PI)}°`);

  const wheelSel = document.getElementById('signs-sel-wheel');
  if (wheelSel) wheelSel.value = _signsUiState.wheelPalette || 'auto';
  _renderSignsCubeDock();
}

function _signEsc(s) {
  return String(s || '').replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
}

function _signSlugify(s) {
  return String(s || '').replace(/\.vsg$/i, '').normalize('NFD').replace(/[\u0300-\u036f]/g, '')
    .toLowerCase().replace(/[^a-z0-9-]+/g, '_').replace(/^[_-]+|[_-]+$/g, '').slice(0, 39) || 'custom_sign';
}

function _signTagsArr(it) {
  const raw = String((it && (it.tags || it.category)) || 'custom');
  const out = [];
  raw.split(',').forEach(s => { const k = s.trim().toLowerCase(); if (k && !out.includes(k)) out.push(k); });
  return out.length ? out : ['custom'];
}

function _signTagLabel(tg) {
  const k = `opt_sign_cat_${tg}`;
  const loc = t(k, '');
  if (loc && loc !== k) return loc;
  return String(tg || '').replace(/[_-]+/g, ' ').replace(/\b\w/g, c => c.toUpperCase());
}

function _signAllTagCounts() {
  const map = new Map();
  _signsUiState.catalog.filter(it => !it.preset).forEach(it => {
    _signTagsArr(it).forEach(tg => map.set(tg, (map.get(tg) || 0) + 1));
  });
  return map;
}

function _renderSignsCatPills() {
  const wrap = document.getElementById('signs-cat-pills');
  if (!wrap) return;
  const counts = _signAllTagCounts();
  const total = _signsUiState.catalog.filter(it => !it.preset).length;
  if (_signsUiState.selectedCat !== 'all' && !counts.has(_signsUiState.selectedCat)) {
    _signsUiState.selectedCat = 'all';
  }
  const tags = Array.from(counts.keys()).sort((a, b) => a.localeCompare(b));
  const pills = [
    ['all', `${t('signs_cat_all', 'All')} (${total})`],
    ...tags.map(tg => [tg, `${_signTagLabel(tg)} (${counts.get(tg)})`])
  ];
  wrap.innerHTML = pills.map(([k, lbl]) =>
    `<button type="button" class="btn btn-sm ${_signsUiState.selectedCat === k ? 'btn-primary' : 'btn-secondary'} signs-cat-btn" data-cat="${_signEsc(k)}">${_signEsc(lbl)}</button>`
  ).join('');
  wrap.querySelectorAll('.signs-cat-btn').forEach(b => b.addEventListener('click', () => {
    _signsUiState.selectedCat = b.getAttribute('data-cat') || 'all';
    _renderSignsCatalogGrid();
  }));
}

function _openSignMetaModal(mode, item) {
  const isUp = mode === 'upload';
  const prev = document.getElementById('sign-meta-modal-overlay');
  if (prev) prev.remove();
  const ov = document.createElement('div');
  ov.id = 'sign-meta-modal-overlay';
  ov.className = 'modal-overlay';
  const allTags = Array.from(_signAllTagCounts().keys()).sort((a, b) => a.localeCompare(b));
  const initName = isUp ? '' : (item.label || item.value || '');
  const initTags = isUp
    ? (_signsUiState.selectedCat !== 'all' ? _signsUiState.selectedCat : '')
    : _signTagsArr(item).join(', ');
  ov.innerHTML = `<div class="modal-box" style="max-width:460px;width:92vw">
    <div class="modal-header"><h3 class="modal-title">${isUp ? '⬆ ' : '🏷️ '}${_signEsc(t(isUp ? 'signs_modal_upload_title' : 'signs_modal_edit_title', isUp ? 'Upload Sign (.vsg)' : 'Edit Sign Name & Tags'))}</h3><button type="button" class="modal-close" aria-label="Close">×</button></div>
    <div style="display:flex;flex-direction:column;gap:.85rem;padding:1rem 1.25rem">
      ${isUp ? `<div class="form-group" style="margin:0"><label style="display:block;margin-bottom:.35rem">${_signEsc(t('signs_field_file', 'VSG File (.vsg)'))}</label><input type="file" id="sm-file" class="input" accept=".vsg,application/octet-stream" style="padding:.45rem"><div id="sm-file-info" style="font-size:.74rem;color:var(--text-muted);margin-top:.25rem;font-family:monospace"></div></div>` : ''}
      <div class="form-group" style="margin:0"><label style="display:block;margin-bottom:.35rem">${_signEsc(t('signs_field_name', 'Sign Name'))}</label><input type="text" id="sm-name" class="input" maxlength="39" placeholder="${_signEsc(t('signs_field_name_ph', 'e.g. Coca-Cola, SEGA, Diner…'))}" value="${_signEsc(initName)}"><div style="font-size:.72rem;color:var(--text-muted);margin-top:.25rem;font-family:monospace">${_signEsc(t('signs_field_file_out', 'File:'))} <strong id="sm-slug" style="color:#00e5ff">${_signEsc(isUp ? 'custom_sign.vsg' : `${item.value}.vsg`)}</strong></div></div>
      <div class="form-group" style="margin:0"><label style="display:block;margin-bottom:.35rem">${_signEsc(t('signs_field_tags', 'Tags (comma-separated)'))}</label><input type="text" id="sm-tags" class="input" maxlength="47" placeholder="${_signEsc(t('signs_field_tags_ph', 'e.g. brands, drinks, vintage'))}" value="${_signEsc(initTags)}">${allTags.length ? `<div id="sm-tag-chips" style="display:flex;flex-wrap:wrap;gap:.35rem;margin-top:.45rem">${allTags.map(tg => `<button type="button" class="btn btn-sm btn-secondary sm-chip" data-tg="${_signEsc(tg)}" style="padding:2px 8px;font-size:.73rem">+ ${_signEsc(tg)}</button>`).join('')}</div>` : ''}</div>
    </div>
    <div class="modal-footer"><button type="button" class="btn btn-secondary sm-cancel">${_signEsc(t('gifs_cancel', 'Cancel'))}</button><button type="button" id="sm-submit" class="btn btn-primary">${_signEsc(isUp ? t('signs_btn_upload_vsg', '⬆ Upload .vsg') : t('signs_btn_save', '💾 Save'))}</button></div>
  </div>`;
  document.body.appendChild(ov);
  const close = () => ov.remove();
  ov.querySelector('.modal-close').onclick = close;
  ov.querySelector('.sm-cancel').onclick = close;
  ov.addEventListener('click', e => { if (e.target === ov) close(); });

  const fEl = ov.querySelector('#sm-file'), fInfo = ov.querySelector('#sm-file-info');
  const nEl = ov.querySelector('#sm-name'), slugEl = ov.querySelector('#sm-slug'), tEl = ov.querySelector('#sm-tags'), subBtn = ov.querySelector('#sm-submit');
  const parseTagsVal = () => tEl.value.split(/[,;]/).map(s => s.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, '_').replace(/^[_-]+|[_-]+$/g, '')).filter(Boolean);
  const syncChips = () => {
    const cur = new Set(parseTagsVal());
    ov.querySelectorAll('.sm-chip').forEach(c => {
      const tg = c.getAttribute('data-tg'), on = cur.has(tg);
      c.className = `btn btn-sm ${on ? 'btn-primary' : 'btn-secondary'} sm-chip`;
      c.textContent = (on ? '✓ ' : '+ ') + tg;
    });
  };
  const syncSlug = () => {
    if (!isUp) return;
    const base = nEl.value.trim() || (fEl && fEl.files[0] ? fEl.files[0].name : '');
    slugEl.textContent = _signSlugify(base) + '.vsg';
  };
  if (fEl) {
    fEl.addEventListener('change', () => {
      const f = fEl.files && fEl.files[0];
      if (!f) { if (fInfo) fInfo.textContent = ''; return; }
      if (fInfo) fInfo.textContent = `${f.name} (${(f.size / 1024).toFixed(1)} KB)`;
      if (!nEl.value.trim()) {
        nEl.value = f.name.replace(/\.vsg$/i, '').replace(/[_-]+/g, ' ').replace(/\b\w/g, c => c.toUpperCase()).trim().slice(0, 39);
      }
      syncSlug();
    });
  }
  nEl.addEventListener('input', syncSlug);
  tEl.addEventListener('input', syncChips);
  ov.querySelectorAll('.sm-chip').forEach(c => c.addEventListener('click', () => {
    const tg = c.getAttribute('data-tg'), arr = parseTagsVal(), idx = arr.indexOf(tg);
    if (idx >= 0) arr.splice(idx, 1); else arr.push(tg);
    tEl.value = arr.join(', ');
    syncChips();
  }));
  syncChips(); syncSlug();

  subBtn.onclick = async () => {
    const label = nEl.value.trim().slice(0, 39);
    const tags = Array.from(new Set(parseTagsVal())).join(',');
    subBtn.disabled = true;
    try {
      if (isUp) {
        const file = fEl && fEl.files && fEl.files[0];
        if (!file) { window.showToast(t('signs_field_file', 'VSG File (.vsg)'), 'warning'); subBtn.disabled = false; return; }
        const slug = _signSlugify(label || file.name);
        const buf = await file.arrayBuffer();
        const qs = `id=${encodeURIComponent(slug)}${label ? `&name=${encodeURIComponent(label)}` : ''}${tags ? `&tags=${encodeURIComponent(tags)}` : ''}`;
        const res = await fetch(`/api/signs/upload?${qs}`, {
          method: 'POST',
          headers: authHeaders({ 'Content-Type': 'application/octet-stream' }),
          body: buf
        });
        const data = await res.json().catch(() => ({}));
        if (!res.ok) throw new Error(data.message || data.error || `HTTP ${res.status}`);
        invalidateCachedEndpoint('/api/signs');
        const list = await API.get('/api/signs');
        if (Array.isArray(list)) _signsUiState.catalog = list;
        const savedId = data.id || slug;
        _signsUiState.selectedId = savedId;
        _signsUiState.resolvedId = savedId;
        await API.post('/api/signs/preempt', _collectSignsLivePayload({ id: savedId }));
        _signsUiState.pinned = true;
        close();
        _syncSignsDomFromState();
        _renderSignsCatalogGrid();
        window.showToast(`${t('signs_toast_uploaded', 'Binary .vsg sign saved to signs/ directory')}: ${label || savedId}`, 'success');
      } else {
        await API.post('/api/signs/meta', { id: item.value, label, tags });
        invalidateCachedEndpoint('/api/signs');
        const list = await API.get('/api/signs');
        if (Array.isArray(list)) _signsUiState.catalog = list;
        close();
        _renderSignsCubeDock();
        _renderSignsCatalogGrid();
        window.showToast(`${t('signs_toast_meta_saved', 'Sign updated')}: ${label || item.value}`, 'success');
      }
    } catch (err) {
      window.showToast(err.message || 'Save failed', 'error');
      subBtn.disabled = false;
    }
  };
}

function _renderSignsCatalogGrid() {
  const grid = document.getElementById('signs-catalog-grid');
  const countBadge = document.getElementById('signs-count-badge');
  if (!grid) return;

  _renderSignsCatPills();
  const signItems = _signsUiState.catalog.filter(it => !it.preset);
  if (countBadge) {
    countBadge.textContent = `VSG1 · ${signItems.length}`;
  }

  const q = (_signsUiState.searchQuery || '').trim().toLowerCase();
  const cat = _signsUiState.selectedCat || 'all';
  const filtered = signItems.filter(it => {
    if (cat !== 'all' && !_signTagsArr(it).includes(cat)) return false;
    if (q) {
      const hay = `${it.value || ''} ${it.label || ''} ${it.tags || it.category || ''}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });

  grid.innerHTML = '';
  filtered.forEach(it => {
    const isActive = (it.value === _signsUiState.selectedId) || (it.value === _signsUiState.resolvedId);
    const cIdx = _signsUiState.cubeFaces.indexOf(it.value);
    const inCube = cIdx >= 0;
    const tgs = _signTagsArr(it);
    const card = document.createElement('div');
    card.setAttribute('role', 'button');
    card.tabIndex = 0;
    card.style.cssText = [
      'display:flex',
      'flex-direction:column',
      'align-items:flex-start',
      'justify-content:space-between',
      'text-align:left',
      'padding:0.55rem 0.65rem',
      'border-radius:8px',
      'min-height:66px',
      'cursor:pointer',
      'transition:border-color 0.15s, background 0.15s',
      isActive
        ? 'border:1px solid #00e5ff; background:rgba(0,229,255,0.16); box-shadow:0 0 12px rgba(0,229,255,0.22);'
        : (inCube
          ? 'border:1px solid rgba(0,229,255,0.45); background:rgba(0,229,255,0.07);'
          : 'border:1px solid rgba(255,255,255,0.1); background:rgba(255,255,255,0.04);')
    ].join(';');

    const topRow = document.createElement('div');
    topRow.style.cssText = 'display:flex; width:100%; justify-content:space-between; align-items:center; gap:0.3rem;';

    const cubeBtn = document.createElement('button');
    cubeBtn.type = 'button';
    cubeBtn.className = 'sign-cube-btn';
    cubeBtn.title = t('signs_cube_dock_title', '4-Face Cube');
    cubeBtn.style.cssText = 'flex-shrink:0; padding:2px 5px; border-radius:5px; font-size:0.7rem; line-height:1.1; cursor:pointer; font-family:monospace; ' +
      (inCube
        ? 'border:1px solid #00e5ff; background:rgba(0,229,255,0.26); color:#00e5ff; font-weight:700;'
        : 'border:1px solid rgba(255,255,255,0.18); background:rgba(255,255,255,0.06); color:#cbd5e1; opacity:0.75;');
    cubeBtn.textContent = inCube ? `🧊${cIdx + 1}` : '🧊';
    cubeBtn.addEventListener('click', e => {
      e.stopPropagation();
      _toggleSignCubeFace(it.value);
    });
    topRow.appendChild(cubeBtn);

    const titleSpan = document.createElement('strong');
    titleSpan.style.cssText = 'font-size:0.8rem; line-height:1.2; color:#fff; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; flex:1;';
    titleSpan.textContent = it.label || it.value;
    topRow.appendChild(titleSpan);

    const metaBtn = document.createElement('button');
    metaBtn.type = 'button';
    metaBtn.className = 'sign-meta-btn';
    metaBtn.title = t('signs_btn_edit_meta', 'Edit name & tags');
    metaBtn.style.cssText = 'flex-shrink:0; padding:1px 5px; border-radius:5px; font-size:0.68rem; line-height:1.1; cursor:pointer; border:1px solid rgba(255,255,255,0.18); background:rgba(255,255,255,0.07); color:#cbd5e1;';
    metaBtn.textContent = '🏷';
    metaBtn.addEventListener('click', e => {
      e.stopPropagation();
      _openSignMetaModal('edit', it);
    });
    topRow.appendChild(metaBtn);

    if (it.fromSd) {
      const delBtn = document.createElement('button');
      delBtn.type = 'button';
      delBtn.className = 'sign-del-btn';
      delBtn.title = t('signs_btn_delete', 'Delete from disk');
      delBtn.style.cssText = 'flex-shrink:0; padding:1px 5px; border-radius:5px; font-size:0.7rem; line-height:1.1; cursor:pointer; border:1px solid rgba(255,82,82,0.35); background:rgba(255,82,82,0.14); color:#ff6b6b;';
      delBtn.textContent = '🗑';
      delBtn.addEventListener('click', async e => {
        e.stopPropagation();
        if (!window.confirm(`${t('signs_confirm_delete', 'Delete this sign file from disk?')}\n(${it.label || it.value})`)) return;
        try {
          await API.delete(`/api/signs/file?id=${encodeURIComponent(it.value)}`);
          const ci = _signsUiState.cubeFaces.indexOf(it.value);
          if (ci >= 0) {
            _signsUiState.cubeFaces.splice(ci, 1);
            if (_signsUiState.pinned) _scheduleSignsLivePush({ _now: true });
          }
          invalidateCachedEndpoint('/api/signs');
          const list = await API.get('/api/signs');
          if (Array.isArray(list)) _signsUiState.catalog = list;
          _renderSignsCubeDock();
          _renderSignsCatalogGrid();
          window.showToast(`${t('signs_toast_deleted', 'Sign deleted')}: ${it.label || it.value}`, 'success');
        } catch (err) {
          window.showToast(err.message || 'Delete failed', 'error');
        }
      });
      topRow.appendChild(delBtn);
    }

    const metaRow = document.createElement('div');
    metaRow.style.cssText = 'display:flex; width:100%; justify-content:space-between; align-items:center; gap:0.3rem; margin-top:0.32rem; font-size:0.68rem; color:var(--text-muted); font-family:monospace;';
    const tagsSpan = document.createElement('span');
    tagsSpan.style.cssText = 'overflow:hidden; text-overflow:ellipsis; white-space:nowrap;';
    tagsSpan.textContent = tgs.map(x => '#' + x).join(' ');
    metaRow.appendChild(tagsSpan);
    const szSpan = document.createElement('span');
    szSpan.style.flexShrink = '0';
    szSpan.textContent = `${it.fromSd ? 'DISK' : 'ROM'}${it.bytes ? ` · ${(Number(it.bytes) / 1024).toFixed(1)}K` : ''}`;
    metaRow.appendChild(szSpan);

    card.appendChild(topRow);
    card.appendChild(metaRow);

    card.addEventListener('click', async () => {
      _signsUiState.selectedId = it.value;
      _signsUiState.resolvedId = it.value;
      if (_signsUiState.mode3d === 'cube4' && _signsUiState.cubeFaces.length > 0 && !_signsUiState.cubeFaces.includes(it.value)) {
        _signsUiState.mode3d = 'auto';
      }
      try {
        await API.post('/api/signs/preempt', _collectSignsLivePayload({
          id: it.value,
          carousel: _signsUiState.carousel
        }));
        _signsUiState.pinned = true;
        _syncSignsDomFromState();
        _renderSignsCatalogGrid();
        window.showToast(`${t('signs_toast_pinned', 'Sign pinned in Max-Priority Preemption on DMD')}: ${it.label || it.value}`, 'success');
      } catch (err) {
        window.showToast(err.message || 'Failed to pin sign', 'error');
      }
    });

    grid.appendChild(card);
  });
}

function _startSignsSyncPolling() {
  if (_signsSyncPollTimer) clearInterval(_signsSyncPollTimer);
  const wrap = document.getElementById('signs-sync-progress-wrap');
  const fill = document.getElementById('signs-sync-progress-fill');
  const lbl = document.getElementById('signs-sync-progress-label');
  const syncBtn = document.getElementById('btn-signs-sync-gh');
  if (wrap) wrap.style.display = 'block';
  if (syncBtn) syncBtn.disabled = true;

  _signsSyncPollTimer = setInterval(async () => {
    try {
      const st = await API.get('/api/signs/sync-status');
      const done = Number(st.completed || 0);
      const tot = Math.max(1, Number(st.total || 42));
      const pct = Math.min(100, Math.round((done * 100) / tot));
      if (fill) fill.style.width = `${pct}%`;
      const blankTag = st.dmdBlanked ? ` · [${t('signs_sync_dmd_blanked', 'DMD LEDs BLANKED')}]` : '';
      const slugTag = st.currentSlug ? ` — ${st.currentSlug}.vsg` : '';
      if (lbl) lbl.textContent = `${done} / ${tot} (.vsg)${slugTag}${blankTag}`;

      if (st.state === 'done') {
        clearInterval(_signsSyncPollTimer);
        _signsSyncPollTimer = null;
        if (syncBtn) syncBtn.disabled = false;
        if (fill) fill.style.width = '100%';
        invalidateCachedEndpoint('/api/signs');
        const list = await API.get('/api/signs');
        if (Array.isArray(list)) _signsUiState.catalog = list;
        _renderSignsCatalogGrid();
        window.showToast(t('signs_toast_synced', 'GitHub Sign Catalog synced to signs/ directory'), 'success');
      } else if (st.state === 'error') {
        clearInterval(_signsSyncPollTimer);
        _signsSyncPollTimer = null;
        if (syncBtn) syncBtn.disabled = false;
        if (lbl) lbl.textContent = `Error: ${st.error || 'Sync failed'}`;
        window.showToast(st.error || 'GitHub catalog sync failed', 'error');
      }
    } catch (_) {}
  }, 500);
}

async function initSignsStudio() {
  if (!_signsBound) {
    _signsBound = true;

    const pinBtn = document.getElementById('btn-signs-pin');
    if (pinBtn) {
      pinBtn.addEventListener('click', async () => {
        try {
          if (_signsUiState.pinned) {
            await API.delete('/api/signs/preempt');
            _signsUiState.pinned = false;
            _syncSignsDomFromState();
            window.showToast(t('signs_toast_resumed', 'Preemption released — normal engine rotation resumed'), 'info');
          } else {
            const targetId = _signsUiState.selectedId || 'mikado_neon';
            await API.post('/api/signs/preempt', _collectSignsLivePayload({
              id: targetId,
              carousel: _signsUiState.carousel
            }));
            _signsUiState.pinned = true;
            _syncSignsDomFromState();
            _renderSignsCatalogGrid();
            window.showToast(t('signs_toast_pinned', 'Sign pinned in Max-Priority Preemption on DMD'), 'success');
          }
        } catch (err) {
          window.showToast(err.message || 'Preemption request failed', 'error');
        }
      });
    }

    const igniteBtn = document.getElementById('btn-signs-ignite');
    if (igniteBtn) {
      igniteBtn.addEventListener('click', () => {
        _scheduleSignsLivePush({ ignite: true, persist: false });
      });
    }

    const carBtn = document.getElementById('btn-signs-carousel');
    if (carBtn) {
      carBtn.addEventListener('click', async () => {
        _signsUiState.carousel = !_signsUiState.carousel;
        _syncSignsDomFromState();
        if (_signsUiState.carousel) {
          const catTarget = (_signsUiState.selectedCat && _signsUiState.selectedCat !== 'all')
            ? `cat_${_signsUiState.selectedCat}`
            : 'random';
          try {
            await API.post('/api/signs/preempt', _collectSignsLivePayload({
              id: catTarget,
              carousel: true
            }));
            _signsUiState.pinned = true;
            _syncSignsDomFromState();
          } catch (_) {}
        } else {
          _scheduleSignsLivePush({ carousel: false });
        }
      });
    }

    document.querySelectorAll('.signs-m3d-btn').forEach(btn => {
      btn.addEventListener('click', () => {
        _signsUiState.mode3d = btn.getAttribute('data-m3d') || 'auto';
        _syncSignsDomFromState();
        _scheduleSignsLivePush();
      });
    });

    const dsBtn = document.getElementById('btn-signs-doublesided');
    if (dsBtn) {
      dsBtn.addEventListener('click', () => {
        _signsUiState.doubleSided = !_signsUiState.doubleSided;
        _syncSignsDomFromState();
        _scheduleSignsLivePush({ _now: true });
      });
    }

    document.querySelectorAll('.signs-layer-chip').forEach(chip => {
      chip.addEventListener('click', () => {
        const key = chip.getAttribute('data-layer');
        if (!key) return;
        _signsUiState.layers[key] = !_signsUiState.layers[key];
        _syncSignsDomFromState();
        _scheduleSignsLivePush();
      });
    });

    const bindSlider = (id, prop) => {
      const el = document.getElementById(id);
      if (!el) return;
      el.addEventListener('input', () => {
        _signsUiState[prop] = parseFloat(el.value);
        _syncSignsDomFromState();
        _scheduleSignsLivePush({ persist: false });
      });
      el.addEventListener('change', () => {
        _scheduleSignsLivePush({ _now: true });
      });
    };
    bindSlider('signs-rng-fiber', 'fiberSpeed');
    bindSlider('signs-rng-neon', 'neonGlow');
    bindSlider('signs-rng-speed3d', 'speed3d');
    bindSlider('signs-rng-depth3d', 'depth3d');
    bindSlider('signs-rng-flicker', 'gasFlicker');
    bindSlider('signs-rng-bloom', 'ledBloom');
    bindSlider('signs-rng-core', 'coreIntensity');
    bindSlider('signs-rng-yaw', 'yawOffset');
    bindSlider('signs-rng-pitch', 'pitchOffset');

    const wheelSel = document.getElementById('signs-sel-wheel');
    if (wheelSel) {
      wheelSel.addEventListener('change', () => {
        _signsUiState.wheelPalette = wheelSel.value || 'auto';
        _scheduleSignsLivePush();
      });
    }

    const resetAngleBtn = document.getElementById('btn-signs-reset-angle');
    if (resetAngleBtn) {
      resetAngleBtn.addEventListener('click', () => {
        _signsUiState.yawOffset = 0;
        _signsUiState.pitchOffset = 0;
        _syncSignsDomFromState();
        _scheduleSignsLivePush();
      });
    }

    const searchEl = document.getElementById('signs-search-input');
    if (searchEl) {
      searchEl.addEventListener('input', () => {
        _signsUiState.searchQuery = searchEl.value || '';
        _renderSignsCatalogGrid();
      });
    }

    const openUploadBtn = document.getElementById('btn-signs-open-upload');
    if (openUploadBtn) {
      openUploadBtn.addEventListener('click', () => _openSignMetaModal('upload'));
    }

    const syncBtn = document.getElementById('btn-signs-sync-gh');
    if (syncBtn) {
      syncBtn.addEventListener('click', async () => {
        try {
          await API.post('/api/signs/sync', {});
          _startSignsSyncPolling();
        } catch (err) {
          window.showToast(err.message || 'Failed to start GitHub sync', 'error');
        }
      });
    }
  }

  try {
    const [catalog, st] = await Promise.all([
      API.get('/api/signs').catch(() => []),
      API.get('/api/signs/state').catch(() => null)
    ]);
    if (Array.isArray(catalog)) {
      _signsUiState.catalog = catalog;
    }
    if (st && typeof st === 'object') {
      _signsUiState.pinned = Boolean(st.pinned);
      _signsUiState.carousel = Boolean(st.carousel);
      _signsUiState.doubleSided = Boolean(st.doubleSided);
      if (st.id) _signsUiState.selectedId = st.id;
      if (st.resolvedId) _signsUiState.resolvedId = st.resolvedId;
      if (st.mode3d) _signsUiState.mode3d = st.mode3d;
      if (st.wheelPalette) _signsUiState.wheelPalette = st.wheelPalette;
      if (typeof st.fiberSpeed === 'number') _signsUiState.fiberSpeed = st.fiberSpeed;
      if (typeof st.neonGlow === 'number') _signsUiState.neonGlow = st.neonGlow;
      if (typeof st.speed3d === 'number') _signsUiState.speed3d = st.speed3d;
      if (typeof st.depth3d === 'number') _signsUiState.depth3d = st.depth3d;
      if (typeof st.gasFlicker === 'number') _signsUiState.gasFlicker = st.gasFlicker;
      if (typeof st.ledBloom === 'number') _signsUiState.ledBloom = st.ledBloom;
      if (typeof st.coreIntensity === 'number') _signsUiState.coreIntensity = st.coreIntensity;
      if (typeof st.yawOffset === 'number') _signsUiState.yawOffset = st.yawOffset;
      if (typeof st.pitchOffset === 'number') _signsUiState.pitchOffset = st.pitchOffset;
      if (st.layers && typeof st.layers === 'object') {
        _signsUiState.layers = Object.assign(_signsUiState.layers, st.layers);
      }
      if (Array.isArray(st.cubeFaces)) {
        _signsUiState.cubeFaces = st.cubeFaces.slice(0, 4);
      }
    }
    _syncSignsDomFromState();
    _renderSignsCatalogGrid();

    const syncSt = await API.get('/api/signs/sync-status').catch(() => null);
    if (syncSt && syncSt.state === 'running') {
      _startSignsSyncPolling();
    }
  } catch (err) {
    console.warn('[Signs] Failed to load state:', err);
  }
}

window.refreshSignsStudioLang = function() {
  if (document.getElementById('page-signs')) {
    _syncSignsDomFromState();
    _renderSignsCatalogGrid();
  }
};



