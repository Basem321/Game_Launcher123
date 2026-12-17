// WebdriverIO configuration for native Tauri E2E testing of the RELEASE
// executable via @wdio/tauri-service with the official external
// tauri-driver provider (Windows). No embedded test plugin and no
// test-only Tauri capabilities are added to production builds.
//
// Safety: the app is launched with APPDATA/LOCALAPPDATA redirected to a
// disposable profile (default: %TEMP%\radial-launcher-e2e-profile) so the
// operator's real %APPDATA%\RadialLauncher data is never touched.
// Override with RADIAL_E2E_PROFILE / RADIAL_E2E_BINARY; set
// RADIAL_E2E_ISOLATE=0 only on a throwaway VM where the real profile is
// disposable anyway.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execSync, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { resetProfileDir, seedExpandedProfile } from './seed-profile.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const workspaceRoot = path.resolve(here, '..', '..');
const realUserRadialDir = path.join(
  process.env.APPDATA || path.join(os.homedir(), 'AppData', 'Roaming'),
  'RadialLauncher',
);
const e2eProfileRoot = process.env.RADIAL_E2E_PROFILE
  || path.join(os.tmpdir(), 'radial-launcher-e2e-profile');
const mockPort = 18791;
const mockBaseUrl = `http://127.0.0.1:${mockPort}`;
const mockPidFile = path.join(e2eProfileRoot, 'mock-api.pid');
const realMtimeFile = path.join(e2eProfileRoot, 'real-profile-mtime.json');

const edgeDriverDir = path.join(os.homedir(), '.local', 'bin', 'msedgedriver');
if (fs.existsSync(edgeDriverDir) && !(process.env.PATH || '').includes(edgeDriverDir)) {
  process.env.PATH = `${edgeDriverDir}${path.delimiter}${process.env.PATH || ''}`;
}

const isolate = process.env.RADIAL_E2E_ISOLATE !== '0';
if (isolate) {
  const appData = path.join(e2eProfileRoot, 'AppData', 'Roaming');
  const localAppData = path.join(e2eProfileRoot, 'AppData', 'Local');
  fs.mkdirSync(appData, { recursive: true });
  fs.mkdirSync(localAppData, { recursive: true });
  process.env.APPDATA = appData;
  process.env.LOCALAPPDATA = localAppData;
}
const expandedRun = process.argv.some((arg) => String(arg).includes('expanded.spec.js'));
const startupWheelPath = path.join(
  process.env.APPDATA || '',
  'RadialLauncher',
  'startup-wheel.json',
);
if (isolate && expandedRun) {
  process.env.RADIAL_LAUNCHER_STARTUP_TARGET = startupWheelPath;
} else {
  delete process.env.RADIAL_LAUNCHER_STARTUP_TARGET;
}

const appBinaryPath = process.env.RADIAL_E2E_BINARY
  || path.join(workspaceRoot, 'target', 'release', 'launcher-ui.exe');
// Optional test-host-only WebView2 arguments (e.g. "--no-sandbox" when the
// automation host itself runs inside a restricted job/sandbox that blocks the
// nested WebView2 renderer sandbox). Unset = production-equivalent defaults.
const webviewArgs = (process.env.RADIAL_E2E_WEBVIEW_ARGS || '').trim().split(/\s+/).filter(Boolean);

const screenshotsDir = path.join(here, 'screenshots');

export const config = {
  runner: 'local',
  specs: ['./specs/**/*.spec.js'],
  maxInstances: 1, // the app enforces a single instance (Local\RadialLauncherUiMutex)
  maxInstancesPerCapability: 1,

  services: [
    ['@wdio/tauri-service', {
      driverProvider: 'external', // official tauri-driver; no embedded plugin in production
      appBinaryPath,
      autoInstallTauriDriver: false, // pre-installed via `cargo install --locked tauri-driver`
      autoDownloadEdgeDriver: true,  // Windows: service manages MSEdgeDriver
      captureBackendLogs: true,
      captureFrontendLogs: true,
      backendLogLevel: 'debug',
      frontendLogLevel: 'debug',
      logDir: path.join(here, 'logs'),
      tauriDriverPort: 4444,
      startTimeout: 90000,
      commandTimeout: 60000,
    }],
  ],

  capabilities: [{
    browserName: 'tauri',
    'tauri:options': {
      application: appBinaryPath,
      ...(webviewArgs.length ? { webviewOptions: { additionalBrowserArguments: webviewArgs } } : {}),
    },
  }],

  logLevel: 'info',
  bail: 0,
  waitforTimeout: 15000,
  connectionRetryTimeout: 180000,
  connectionRetryCount: 3,

  framework: 'mocha',
  mochaOpts: {
    ui: 'bdd',
    timeout: 120000,
  },

  reporters: ['spec'],

  onPrepare: async (_config, _capabilities, specs) => {
    const specList = (specs || _config?.specs || []).map(String);
    if (specList.length > 1) {
      throw new Error(
        'Run specs in separate WebdriverIO invocations (npm run test:e2e) ' +
        'so each scenario group gets its own seeded isolated profile.',
      );
    }
    if (!fs.existsSync(appBinaryPath)) {
      throw new Error(
        `Release executable not found at ${appBinaryPath}. ` +
        'Build it first: cargo build --workspace --release ' +
        '(or set RADIAL_E2E_BINARY to the built launcher-ui.exe).',
      );
    }
    // The launcher is single-instance; a running production instance would
    // make the test instance exit immediately. Fail fast with a clear message.
    try {
      const out = execSync('tasklist /FI "IMAGENAME eq launcher-ui.exe" /NH', { encoding: 'utf8' });
      if (/launcher-ui\.exe/i.test(out)) {
        throw new Error(
          'A launcher-ui.exe instance is already running (single-instance app). ' +
          'Close the production launcher before running E2E tests.',
        );
      }
    } catch (err) {
      if (err.message.includes('already running')) throw err;
      // tasklist unavailable etc. — proceed; the session timeout will surface problems.
    }
    fs.mkdirSync(screenshotsDir, { recursive: true });
    fs.mkdirSync(path.join(here, 'logs'), { recursive: true });
    fs.mkdirSync(e2eProfileRoot, { recursive: true });

    const beforeMtime = fs.existsSync(realUserRadialDir)
      ? fs.statSync(realUserRadialDir).mtimeMs
      : null;
    fs.writeFileSync(realMtimeFile, JSON.stringify({ realUserRadialDir, beforeMtime }));

    const mockScript = path.resolve(workspaceRoot, 'tests', 'mock-api', 'mock_media_api.py');
    const mockProc = spawn('py', ['-3.13', mockScript, '--port', String(mockPort)], {
      cwd: workspaceRoot,
      env: { ...process.env, RADIAL_MOCK_DELAY_SECS: '1' },
      stdio: 'ignore',
      detached: true,
    });
    mockProc.unref();
    fs.writeFileSync(mockPidFile, String(mockProc.pid));
    const deadline = Date.now() + 5000;
    while (Date.now() < deadline) {
      try {
        const res = await fetch(`${mockBaseUrl}/health`);
        if (res.ok) break;
      } catch {
        // waiting for mock server
      }
      await new Promise((r) => setTimeout(r, 150));
    }
  },

  beforeSession: (_config, _capabilities, specs) => {
    if (!isolate) return;
    const target = String(specs?.[0] || '');
    if (target.endsWith('expanded.spec.js')) {
      seedExpandedProfile(process.env.APPDATA, mockBaseUrl);
    } else {
      resetProfileDir(process.env.APPDATA);
    }
  },

  onComplete: () => {
    if (fs.existsSync(mockPidFile)) {
      const pid = Number(fs.readFileSync(mockPidFile, 'utf8').trim());
      if (Number.isFinite(pid) && pid > 0) {
        try { process.kill(pid); } catch { /* already stopped */ }
      }
      fs.rmSync(mockPidFile, { force: true });
    }
    if (fs.existsSync(realMtimeFile)) {
      const { beforeMtime } = JSON.parse(fs.readFileSync(realMtimeFile, 'utf8'));
      const afterMtime = fs.existsSync(realUserRadialDir)
        ? fs.statSync(realUserRadialDir).mtimeMs
        : null;
      if (beforeMtime !== afterMtime) {
        throw new Error(
          `Isolation failure: real %APPDATA%\\RadialLauncher mtime changed (${beforeMtime} -> ${afterMtime})`,
        );
      }
    }
  },

  afterTest: async (test, context, { error }) => {
    if (error) {
      const stamp = new Date().toISOString().replace(/[:.]/g, '-');
      const file = path.join(screenshotsDir, `failure-${stamp}.png`);
      try {
        await browser.saveScreenshot(file);
        console.log(`[e2e] failure screenshot: ${file}`);
      } catch {
        // app may already have exited; screenshot is best-effort diagnostics
      }
    }
  },
};
