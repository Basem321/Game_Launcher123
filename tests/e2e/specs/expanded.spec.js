// Expanded Phase 2 WebdriverIO E2E workflows against the real Release executable.
// Runs against the isolated %TEMP%\radial-launcher-e2e-profile seeded by wdio.conf.js.
// Never launches real host games and never touches %APPDATA%\RadialLauncher.

import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const shotsDir = path.resolve(here, '..', 'screenshots');

async function shot(name) {
  await browser.saveScreenshot(path.join(shotsDir, name));
}

// Find a viewport point that actually hit-tests a rendered slice group at the
// current transform (a CSS-rotated wheel has radial gaps at fixed angles).
async function slicePoint() {
  return browser.execute(() => {
    const svg = document.getElementById('wheelSvg');
    const r = svg.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    const step = Math.max(4, Math.floor(r.width / 80));
    for (let radius = r.width * 0.22; radius <= r.width * 0.46; radius += step) {
      for (let deg = 0; deg < 360; deg += 5) {
        const a = (deg * Math.PI) / 180;
        const x = cx + Math.cos(a) * radius;
        const y = cy + Math.sin(a) * radius;
        const el = document.elementFromPoint(x, y);
        if (el && el.closest && el.closest('#wheelSlices .slice-group')) {
          return { x: Math.round(x), y: Math.round(y) };
        }
      }
    }
    return null;
  });
}

// Seeded fixture profile: 16 Fixture A-P games + 4 mock:* entries, PAGE_SIZE 8.
// Page 1: [Fixture Charlie (pinned), Alpha, Bravo, Delta, Echo, Foxtrot, Golf, Hotel]
// Page 2: [India, Juliet, Kilo, Lima, Mike, November, Oscar, Papa]
// Page 3: [mock:corrupt_image, mock:delayed, mock:ok, mock:server_error]
const SEEDED_GAME_TOTAL = 20;
const SEEDED_PAGE_SIZE = 8;

// Surprise Me picks Math.floor(Math.random() * visibleGames.length) across
// every page. Pin Math.random only for the duration of the click so the
// landing is deterministic without touching production randomness.
async function withForcedRandom(value, action) {
  await browser.execute((forced) => {
    window.__e2eRandom = { original: Math.random, value: forced };
    Math.random = () => forced;
  }, value);
  try {
    return await action();
  } finally {
    await browser.execute(() => {
      if (window.__e2eRandom) {
        Math.random = window.__e2eRandom.original;
        delete window.__e2eRandom;
      }
    });
  }
}

function landingRandomValue(globalIndex) {
  // +0.5 keeps the floor stable even if floating-point multiplication rounds.
  return (globalIndex + 0.5) / SEEDED_GAME_TOTAL;
}

async function settleOnTitle(title, timeout = 15000) {
  await browser.waitUntil(
    async () => ((await $('#gameTitle').getText()) || '').includes(title),
    { timeout, timeoutMsg: `details title did not settle on "${title}"` },
  );
  await browser.waitUntil(
    async () => browser.execute(() => {
      const el = document.getElementById('wheelSvg');
      return el.style.transform === 'rotate(0deg)' && el.style.transition === 'none';
    }),
    { timeout, timeoutMsg: `spin did not settle cleanly on "${title}"` },
  );
  await browser.pause(120);
}

async function expectSelection(title, pageLabel) {
  await browser.waitUntil(
    async () => ((await $('#gameTitle').getText()) || '').includes(title),
    { timeout: 5000, timeoutMsg: `details title did not become "${title}"` },
  );
  expect(await $('#pageBtn').getText()).toContain(pageLabel);
  expect(await $('#centerHub').getAttribute('title')).toBe(`Launch ${title}`);
  const activeLabel = await browser.execute(() => {
    const active = document.querySelector('#wheelSlices .slice-group.active');
    return active ? active.getAttribute('aria-label') : null;
  });
  expect(activeLabel).toBe(`Launch ${title}`);
}

// Previous tests may leave the wheel on any random page/selection. Keyboard
// arrows wrap only within the current page, so walk back to page 1 before
// normalizing the selection to the pinned Fixture Charlie.
async function ensureWheelOnPinnedPage() {
  await browser.execute(() => document.activeElement?.blur?.());
  for (let i = 0; i < 6; i += 1) {
    if ((await $('#pageBtn').getText()).includes('Page 1/')) break;
    await browser.keys(['PageUp']);
    await browser.pause(120);
  }
  for (let i = 0; i < 25; i += 1) {
    if ((await $('#gameTitle').getText()).includes('Fixture Charlie')) break;
    await browser.keys(['ArrowLeft']);
    await browser.pause(60);
  }
  expect(await $('#pageBtn').getText()).toContain('Page 1/');
  expect(await $('#gameTitle').getText()).toContain('Fixture Charlie');
}

describe('Radial Launcher — Phase 2 Expanded Workflows', () => {
  before(async () => {
    await $('#wheelSvg').waitForExist({ timeout: 60000 });
    await browser.waitUntil(
      async () => (await $$('#wheelSlices .slice-group')).length >= 8,
      { timeout: 20000, timeoutMsg: 'Seeded wheel slices did not render' },
    );
    await browser.waitUntil(
      async () => ((await $('#gameTitle').getText()) || '').includes('Fixture Charlie'),
      { timeout: 10000, timeoutMsg: 'Pinned seeded fixture did not render initially' },
    );
    await browser.execute(() => {
      window.__e2eErrors = [];
      window.addEventListener('error', (e) => window.__e2eErrors.push(String(e.message || e.error)));
      window.addEventListener('unhandledrejection', (e) => window.__e2eErrors.push(String(e.reason)));
    });
  });

  it('leads with the pinned game and restores wheel order after Cards filtering/sorting', async () => {
    const initialTitle = await $('#gameTitle').getText();
    expect(initialTitle).toContain('Fixture Charlie');
    await shot('05-seeded-wheel.png');

    await $('#viewCardsBtn').click();
    await $('#cardsView').waitForDisplayed({ timeout: 10000 });
    await $('#cardSearch').setValue('Fixture');
    await $('#cardSort').selectByAttribute('value', 'nameDesc');
    await browser.pause(350);

    const cards = await $$('#cardsGrid .game-tile');
    expect(cards.length).toBeGreaterThanOrEqual(8);

    // Switch back to Wheel View: pinned Fixture Charlie must still lead Page 1.
    await $('#viewWheelBtn').click();
    await $('#wheelSvg').waitForDisplayed();
    await browser.pause(300);

    const slicesBack = await $$('#wheelSlices .slice-group');
    expect(await slicesBack[0].getAttribute('aria-label')).toContain('Fixture Charlie');

    // Empty search state in Cards View + clear filters recovery.
    await $('#viewCardsBtn').click();
    await $('#cardSearch').setValue('zzz-no-such-game-phase2');
    await browser.pause(350);
    await expect($('#cardsEmpty')).toBeDisplayed();
    await $('#cardsEmptyClear').click();
    await browser.pause(300);
    await $('#viewWheelBtn').click();
  });

  it('opens synthetic wheels (Timeline, Wrapped, Gamble) and returns via Escape', async () => {
    // Select the seeded metadata-rich fixture (pinned, so it leads the wheel).
    for (let i = 0; i < 25; i += 1) {
      if ((await $('#gameTitle').getText()).includes('Fixture Charlie')) break;
      await browser.keys(['ArrowLeft']);
      await browser.pause(80);
    }
    expect(await $('#gameTitle').getText()).toContain('Fixture Charlie');
    for (const [key, labelPattern] of [
      ['t', /Fixture Charlie/],
      ['w', /launches/],
      ['g', /./],
    ]) {
      await browser.keys([key]);
      await browser.waitUntil(
        async () => (await $('#centerHub').getAttribute('data-mode')) === 'back',
        { timeout: 5000, timeoutMsg: `Synthetic wheel for "${key}" did not open` },
      );
      await browser.pause(250);
      await expect($('#wheelSvg')).toBeDisplayed();
      expect((await $$('#wheelSlices .slice-group')).length).toBeGreaterThan(0);
      const sliceLabels = await browser.execute(() =>
        [...document.querySelectorAll('#wheelSlices .slice-group')]
          .map((g) => g.getAttribute('aria-label')).join(' | '));
      expect(sliceLabels).toMatch(labelPattern);
      expect((await $('#gameTitle').getText()).length).toBeGreaterThan(0);
      await browser.keys(['Escape']);
      await browser.waitUntil(
        async () => (await $('#centerHub').getAttribute('data-mode')) !== 'back',
        { timeout: 5000, timeoutMsg: `Escape did not restore base wheel from "${key}"` },
      );
      await browser.pause(200);
    }
    const slicesAfter = await $$('#wheelSlices .slice-group');
    expect(await slicesAfter[0].getAttribute('aria-label')).toContain('Fixture Charlie');
  });

  it('suppresses pointer hover/leave/click/contextmenu during spin and resumes after settle', async () => {
    const wheel = await $('#wheelSvg');
    const rect = await browser.execute(() => {
      const r = document.getElementById('wheelSvg').getBoundingClientRect();
      return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), w: Math.round(r.width) };
    });

    await $('#spinBtn').click();
    await browser.pause(150);

    // Mid-spin pointer sweep targeting a real slice, leave wheel, left-click,
    // and right-click must not open itemMenu or launch during rotation.
    const midPoint = await slicePoint();
    expect(midPoint).not.toBeNull();
    await browser.performActions([{
      type: 'pointer',
      id: 'mouse',
      parameters: { pointerType: 'mouse' },
      actions: [
        { type: 'pointerMove', duration: 0, x: midPoint.x, y: midPoint.y },
        { type: 'pointerMove', duration: 50, x: rect.x - 80, y: rect.y + 40 },
        { type: 'pointerMove', duration: 0, x: midPoint.x, y: midPoint.y },
        { type: 'pointerDown', button: 0 },
        { type: 'pointerUp', button: 0 },
        { type: 'pointerDown', button: 2 },
        { type: 'pointerUp', button: 2 },
        { type: 'pointerMove', duration: 50, x: Math.max(5, rect.x - rect.w), y: 10 },
      ],
    }]);
    await browser.releaseActions();

    const menuDisplayMidSpin = await browser.execute(() => getComputedStyle(document.getElementById('itemMenu')).display);
    expect(menuDisplayMidSpin).toBe('none');

    // Wait for spin animation to settle.
    await browser.pause(3800);
    await shot('06-post-spin.png');

    // After settle, right-clicking a slice opens #itemMenu normally.
    const postPoint = await slicePoint();
    expect(postPoint).not.toBeNull();
    await browser.performActions([{
      type: 'pointer',
      id: 'mouse',
      parameters: { pointerType: 'mouse' },
      actions: [
        { type: 'pointerMove', duration: 0, x: postPoint.x, y: postPoint.y },
        { type: 'pointerDown', button: 2 },
        { type: 'pointerUp', button: 2 },
      ],
    }]);
    await browser.releaseActions();
    await browser.pause(200);
    const menuDisplayPostSpin = await browser.execute(() => getComputedStyle(document.getElementById('itemMenu')).display);
    expect(menuDisplayPostSpin).not.toBe('none');
    await $('#gameTitle').click();
    await browser.pause(200);
  });

  it('keeps keyboard selection safe and blocks context changes during a delayed spin backend', async () => {
    // Normalize to page 1 and the pinned fixture (deterministic starting slice).
    await ensureWheelOnPinnedPage();
    const pageBefore = await $('#pageBtn').getText();
    const labelsBefore = await browser.execute(() =>
      [...document.querySelectorAll('#wheelSlices .slice-group')].map((g) => g.getAttribute('aria-label')));

    // Delay only the real spin_wheel bridge command so the pending-backend
    // window is deterministic; every other command passes straight through.
    await browser.execute(() => {
      const bridge = window.RadialBridge;
      const orig = bridge.invoke.bind(bridge);
      const control = { calls: 0, released: false, orig };
      control.release = () => {
        if (control.released) return;
        control.released = true;
        control.pendingRelease?.();
      };
      bridge.invoke = (cmd, args) => {
        if (cmd === 'spin_wheel') {
          control.calls += 1;
          return new Promise((resolve, reject) => {
            control.pendingRelease = () => orig(cmd, args).then(resolve, reject);
          });
        }
        return orig(cmd, args);
      };
      window.__e2eSpin = control;
    });

    let settled = false;
    try {
      // Force the random Surprise Me landing onto page 1 (index 0 = Fixture Charlie).
      await withForcedRandom(landingRandomValue(0), () => $('#spinBtn').click());
      await browser.waitUntil(
        async () => (await browser.execute(() => window.__e2eSpin.calls)) === 1,
        { timeout: 5000, timeoutMsg: 'spin_wheel backend was not invoked' },
      );
      await browser.execute(() => document.activeElement?.blur?.());

      // Safe selection during backend latency: details follow the arrow key.
      await browser.keys(['ArrowRight']);
      await browser.pause(150);
      expect(await $('#gameTitle').getText()).toContain('Fixture Alpha');
      const descAfterSelect = await $('#gameDesc').getText();

      // Context-changing shortcuts and repeated spin triggers stay blocked.
      for (const key of ['PageDown', 'q', 'c', 't', 'g', 's', 'Space']) {
        await browser.keys([key]);
        await browser.pause(60);
      }
      expect(await $('#gameTitle').getText()).toContain('Fixture Alpha');
      expect(await $('#pageBtn').getText()).toBe(pageBefore);
      expect(await $('#gameDesc').getText()).toBe(descAfterSelect);
      expect(await $('#centerHub').getAttribute('data-mode')).toBe('gamble');
      const labelsDuring = await browser.execute(() =>
        [...document.querySelectorAll('#wheelSlices .slice-group')].map((g) => g.getAttribute('aria-label')));
      expect(labelsDuring).toEqual(labelsBefore);
      expect(await browser.execute(() => window.__e2eSpin.calls)).toBe(1);

      // Release the backend: the CSS animation starts and arrow selection
      // during the animation remains safe and synchronized.
      await browser.execute(() => window.__e2eSpin.release());
      await browser.waitUntil(
        async () => browser.execute(() => {
          const el = document.getElementById('wheelSvg');
          return el.style.transition.includes('transform') && el.style.transform !== 'rotate(0deg)';
        }),
        { timeout: 5000, timeoutMsg: 'spin CSS animation did not start' },
      );

      await browser.keys(['ArrowLeft']);
      await browser.pause(120);
      expect(await $('#gameTitle').getText()).toContain('Fixture Charlie');
      await browser.keys(['ArrowRight']);
      await browser.pause(120);
      expect(await $('#gameTitle').getText()).toContain('Fixture Alpha');

      // Context changes remain blocked during the CSS animation too.
      await browser.keys(['PageUp']);
      await browser.pause(80);
      expect(await $('#pageBtn').getText()).toBe(pageBefore);
      expect(await $('#gameTitle').getText()).toContain('Fixture Alpha');

      // Settlement must preserve the user's arrow-chosen game and reset motion.
      await browser.waitUntil(
        async () => browser.execute(() => {
          const el = document.getElementById('wheelSvg');
          return el.style.transform === 'rotate(0deg)' && el.style.transition === 'none';
        }),
        { timeout: 15000, timeoutMsg: 'spin did not settle cleanly' },
      );
      settled = true;
      await browser.pause(200);
      expect(await $('#gameTitle').getText()).toContain('Fixture Alpha');
      expect(await $('#pageBtn').getText()).toBe(pageBefore);
      const labelsAfter = await browser.execute(() =>
        [...document.querySelectorAll('#wheelSlices .slice-group')].map((g) => g.getAttribute('aria-label')));
      expect(labelsAfter).toEqual(labelsBefore);
    } finally {
      await browser.execute(() => {
        const control = window.__e2eSpin;
        if (!control) return;
        if (!control.released) control.release();
        window.RadialBridge.invoke = control.orig;
        delete window.__e2eSpin;
      });
      if (!settled) await browser.pause(3500);
    }
  });

  it('lands Surprise Me on every page deterministically and keeps keyboard selection, details, and page boundaries in sync', async () => {
    await ensureWheelOnPinnedPage();
    // Each scenario starts from the state left by the previous one, so the
    // loop also proves repeated spins work across page jumps and selections.
    const scenarios = [
      {
        globalIndex: 2, pageLabel: 'Page 1/3',
        landed: 'Fixture Bravo', right: 'Fixture Delta', left: 'Fixture Alpha',
        first: 'Fixture Charlie', last: 'Fixture Hotel',
      },
      {
        globalIndex: SEEDED_PAGE_SIZE + 2, pageLabel: 'Page 2/3',
        landed: 'Fixture Kilo', right: 'Fixture Lima', left: 'Fixture Juliet',
        first: 'Fixture India', last: 'Fixture Papa',
      },
      {
        globalIndex: SEEDED_PAGE_SIZE * 2 + 2, pageLabel: 'Page 3/3',
        landed: 'mock:ok', right: 'mock:server_error', left: 'mock:delayed',
        first: 'mock:corrupt_image', last: 'mock:server_error',
      },
    ];

    for (const s of scenarios) {
      await withForcedRandom(landingRandomValue(s.globalIndex), () => $('#spinBtn').click());
      await settleOnTitle(s.landed);
      await expectSelection(s.landed, s.pageLabel);

      // Arrow keys preserve game identity and details synchronization.
      await browser.keys(['ArrowRight']);
      await browser.pause(80);
      await expectSelection(s.right, s.pageLabel);
      await browser.keys(['ArrowLeft']);
      await browser.pause(80);
      await expectSelection(s.landed, s.pageLabel);

      // Walk to the first slice of the page, then verify both wrap edges.
      for (let i = 0; i < SEEDED_PAGE_SIZE; i += 1) {
        if (((await $('#gameTitle').getText()) || '').includes(s.first)) break;
        await browser.keys(['ArrowLeft']);
        await browser.pause(60);
      }
      await expectSelection(s.first, s.pageLabel);
      await browser.keys(['ArrowLeft']);
      await browser.pause(80);
      await expectSelection(s.last, s.pageLabel);
      await browser.keys(['ArrowRight']);
      await browser.pause(80);
      await expectSelection(s.first, s.pageLabel);
    }

    // Page boundaries: PageDown wraps from the last page to page 1,
    // PageUp wraps back to the last page; both reset selection to slice 0.
    await browser.keys(['PageDown']);
    await browser.pause(120);
    await expectSelection('Fixture Charlie', 'Page 1/3');
    await browser.keys(['PageUp']);
    await browser.pause(120);
    await expectSelection('mock:corrupt_image', 'Page 3/3');
    await browser.keys(['PageUp']);
    await browser.pause(120);
    await expectSelection('Fixture India', 'Page 2/3');
    await browser.keys(['PageDown']);
    await browser.pause(120);
    await expectSelection('mock:corrupt_image', 'Page 3/3');
  });

  it('handles rapid game switching, Fix Match modal, and heroFrame video error/unsafe URL fallback', async () => {
    for (let i = 0; i < 4; i += 1) {
      await browser.keys(['ArrowRight']);
      await browser.pause(60);
    }
    await browser.pause(400);
    const title = await $('#gameTitle').getText();
    expect(title.length).toBeGreaterThan(0);

    // Open Fix Match modal and inspect controls.
    await $('#fixBtn').click();
    await $('#modalBody').waitForDisplayed({ timeout: 10000 });
    await expect($('#fixProvider')).toBeDisplayed();
    await expect($('#fixSearch')).toBeDisplayed();
    await expect($('#fixMatchId')).toBeDisplayed();
    await shot('07-fix-match.png');
    await $('#modalCloseBtn').click();
    await browser.pause(250);

    // Inspect heroFrame video behavior for unsafe URL (Fixture Bravo) and broken mp4 (Fixture Alpha).
    await browser.execute(() => {
      window.RadialBridge.updateHero({
        title: 'Fixture Bravo',
        posterUrl: 'http://127.0.0.1:18791/img/ok.png',
        videoUrl: 'file:///C:/invalid/trailer.mp4',
        videoType: 'mp4',
      });
    });
    await browser.pause(200);
    const frame = await $('#heroFrame');
    await browser.switchFrame(frame);
    const bravoControlsDisplay = await browser.execute(() => getComputedStyle(document.getElementById('controlsBar')).display);
    expect(bravoControlsDisplay).toBe('none');
    await browser.switchFrame(null);

    await browser.execute(() => {
      window.RadialBridge.updateHero({
        title: 'Fixture Alpha',
        posterUrl: 'http://127.0.0.1:18791/img/ok.png',
        videoUrl: 'http://127.0.0.1:18791/video/broken.mp4',
        videoType: 'mp4',
      });
    });
    await browser.pause(500);
    await browser.switchFrame(frame);
    const alphaControlsDisplay = await browser.execute(() => getComputedStyle(document.getElementById('controlsBar')).display);
    expect(alphaControlsDisplay).toBe('none');
    await browser.switchFrame(null);
  });

  it('persists audio mute setting, handles tab/window lifecycle, and finishes with zero fatal errors', async () => {
    await $('#settingsBtn').click();
    await $('#modalBody').waitForDisplayed({ timeout: 10000 });
    const muteBox = await $('#optMute');
    if (!(await muteBox.isSelected())) await muteBox.click();
    await $('#modalSaveBtn').click();
    await browser.pause(300);

    await $('#settingsBtn').click();
    await $('#modalBody').waitForDisplayed({ timeout: 10000 });
    expect(await $('#optMute').isSelected()).toBe(true);
    await $('#optMute').click();
    await $('#modalSaveBtn').click();
    await browser.pause(300);

    // Tab switching + resize stress.
    await $('#tabbtn-guard').click();
    await browser.pause(250);
    await $('#tabbtn-launcher').click();
    await browser.setWindowSize(1024, 680);
    await browser.pause(300);
    await browser.setWindowSize(1280, 760);
    await browser.pause(300);
    await shot('08-final-healthy.png');

    const ready = await browser.execute(() => document.readyState);
    expect(ready).toBe('complete');
    const errors = await browser.execute(() => window.__e2eErrors || []);
    expect(errors).toEqual([]);
  });
});
