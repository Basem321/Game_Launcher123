import { invoke, state } from "./state.js";
import { launchSelected, nextPage, stepSelection } from "./navigation.js";

let gamepadPollInFlight = false;
export async function pollGamepad() {
  if (!state.features.xinput) return;
  // BUG-114: never overlap polls (out-of-order completions corrupted
  // edge detection); process every pressed edge, not just the first.
  if (gamepadPollInFlight) return;
  gamepadPollInFlight = true;
  try {
    const buttons = await invoke("poll_gamepad", {});
    if (buttons === null || buttons === state.lastGamepadButtons) return;
    const pressed = buttons & ~state.lastGamepadButtons;
    if (pressed & 0x1000) launchSelected();
    if (pressed & 0x2000) nextPage();
    if (pressed & 0x0100) stepSelection(-1);
    if (pressed & 0x0200) stepSelection(1);
    state.lastGamepadButtons = buttons;
  } catch {} finally {
    gamepadPollInFlight = false;
  }
}

