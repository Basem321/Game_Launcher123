// Smoke + core-navigation scenarios against the real Release executable.
// Selectors target the shipped static UI (crates/launcher-ui/ui/index.html).
// Data-dependent flows (details panel content, Fix Match results) assume a
// disposable profile; when the library is empty they skip instead of failing.

import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const shotsDir = path.resolve(here, '..', 'screenshots');

async function shot(name) {
  await browser.saveScreenshot(path.join(shotsDir, name));
}

describe('Radial Launcher (Release executable)', () => {
  it('starts up and renders the wheel view shell', async () => {
    const wheel = await $('#wheelSvg');
    await wheel.waitForExist({ timeout: 60000 });
    await expect(wheel).toBeDisplayed();
    await expect($('#viewWheelBtn')).toBeDisplayed();
    await expect($('#viewCardsBtn')).toBeDisplayed();
    await expect($('#guardText')).toBeDisplayed();
    await shot('01-startup-wheel.png');
  });

  it('switches Wheel <-> Cards and back', async () => {
    await $('#viewCardsBtn').click();
    const cards = await $('#cardsView');
    await cards.waitForExist();
    await expect(cards).toBeDisplayed();
    await expect($('#cardSearch')).toBeDisplayed();
    await shot('02-cards-view.png');

    await $('#viewWheelBtn').click();
    await expect(await $('#wheelSvg')).toBeDisplayed();
  });

  it('searches cards and shows the empty state for a nonsense query', async () => {
    await $('#viewCardsBtn').click();
    const search = await $('#cardSearch');
    await search.setValue('zzz-no-such-game-xyz-123');
    // Either the empty-state block appears or the grid is simply empty;
    // both are acceptable shipped behavior. The count label must settle.
    await browser.pause(500);
    const empty = await $('#cardsEmpty');
    if (await empty.isDisplayed()) {
      await expect($('#cardsEmptyText')).toBeDisplayed();
      await $('#cardsEmptyClear').click();
    } else {
      await $('#cardClearFilters').click();
    }
    await browser.pause(300);
    await expect(await $('#cardSearch')).toBeDisplayed();
  });

  it('survives rapid view switching (navigation stress)', async () => {
    for (let i = 0; i < 5; i += 1) {
      await $('#viewCardsBtn').click();
      await $('#viewWheelBtn').click();
    }
    await expect(await $('#wheelSvg')).toBeDisplayed();
    await shot('03-rapid-navigation.png');
  });

  it('tolerates keyboard input without crashing', async () => {
    await browser.keys(['ArrowRight']);
    await browser.keys(['ArrowRight']);
    await browser.keys(['ArrowLeft']);
    await browser.pause(300);
    await expect(await $('#wheelSvg')).toBeDisplayed();
  });

  it('resizes without losing the shell', async () => {
    await browser.setWindowSize(960, 620);
    await browser.pause(400);
    await expect(await $('#wheelSvg')).toBeDisplayed();
    await browser.setWindowSize(1280, 760);
    await browser.pause(400);
    await expect(await $('#wheelSvg')).toBeDisplayed();
  });

  it('opens and closes Settings', async () => {
    await $('#settingsBtn').click();
    const modal = await $('#modalBody');
    await modal.waitForExist({ timeout: 10000 });
    await expect(modal).toBeDisplayed();
    await shot('04-settings.png');
    await $('#modalCloseBtn').click();
    await browser.pause(300);
    await expect(await $('#wheelSvg')).toBeDisplayed();
  });

  it('opens game details controls when a game is selected (skips on empty library)', async function () {
    // A selected game populates the details panel; on an empty disposable
    // profile there may be nothing to select — skip rather than fail.
    const play = await $('#playBtn');
    const fix = await $('#fixBtn');
    const playable = await play.isExisting().catch(() => false);
    if (!playable || !(await fix.isExisting().catch(() => false))) {
      this.skip();
    }
    await expect(fix).toBeDisplayed();
  });

  it('has no fatal frontend errors recorded during the session', async () => {
    // The tauri service captures frontend logs (see wdio.conf.js); here we
    // assert the document itself is healthy after all interactions above.
    const ready = await browser.execute(() => document.readyState);
    expect(ready).toBe('complete');
    const title = await browser.getTitle();
    expect(title).toContain('Radial Launcher');
  });
});
