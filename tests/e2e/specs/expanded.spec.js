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

describe('Radial Launcher — Phase 2 Expanded Workflows', () => {
  before(async () => {
    await $('#wheelSvg').waitForExist({ timeout: 60000 });
    await browser.waitUntil(
      async () => (await $$('#wheelSlices .slice-group')).length >= 8,
      { timeout: 20000, timeoutMsg: 'Seeded wheel slices did not render' },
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

    const cards = await $$('#cardsGrid .game-card');
    expect(cards.length).toBeGreaterThanOrEqual(8);

    // Switch back to Wheel View: pinned Fixture Charlie must still lead Page 1.
    await $('#viewWheelBtn').click();
    await $('#wheelSvg').waitForDisplayed();
    await browser.pause(300);

    const firstSliceAria = await $('#wheelSlices .slice-group').getAttribute('aria-label');
    expect(firstSliceAria).toContain('Fixture Charlie');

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
    for (const [key, expectedTitle] of [['t', 'Timeline'], ['w', 'Gaming Wrapped'], ['g', 'Random']]) {
      await browser.keys([key]);
      await browser.pause(350);
      await expect($('#wheelSvg')).toBeDisplayed();
      expect((await $$('#wheelSlices .slice-group')).length).toBeGreaterThan(0);
      expect(await $('#gameTitle').getText()).toContain(expectedTitle);
      const centerMode = await $('#centerHub').getAttribute('data-mode');
      expect(centerMode).toBe('back');
      await browser.keys(['Escape']);
      await browser.pause(300);
    }
    const firstSliceAria = await $('#wheelSlices .slice-group').getAttribute('aria-label');
    expect(firstSliceAria).toContain('Fixture Charlie');
  });

  it('suppresses pointer hover/leave/click/contextmenu during spin and resumes after settle', async () => {
    const wheel = await $('#wheelSvg');
    const rect = await browser.execute(() => {
      const r = document.getElementById('wheelSvg').getBoundingClientRect();
      return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), w: Math.round(r.width) };
    });

    await $('#spinBtn').click();
    await browser.pause(150);

    // Mid-spin pointer sweep, leave wheel, left-click, and right-click must not open itemMenu.
    await browser.performActions([{
      type: 'pointer',
      id: 'mouse',
      parameters: { pointerType: 'mouse' },
      actions: [
        { type: 'pointerMove', duration: 0, x: rect.x + 80, y: rect.y - 40 },
        { type: 'pointerMove', duration: 50, x: rect.x - 80, y: rect.y + 40 },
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
    await browser.performActions([{
      type: 'pointer',
      id: 'mouse',
      parameters: { pointerType: 'mouse' },
      actions: [
        { type: 'pointerMove', duration: 0, x: rect.x + 70, y: rect.y - 70 },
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
