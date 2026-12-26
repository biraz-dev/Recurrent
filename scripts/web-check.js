// Load the web build in headless Chromium (software WebGL2), wait until the
// game draws, play a few moves and save screenshots. Exits 1 if the page
// logged an error, never started, or shows a blank view once started.
//
//   node scripts/web-check.js OUT_DIR [URL_QUERY] [BASE_URL] [--phone] [--touch] [--timeout=SECONDS]
//
// Serve target/web first (scripts/build-web.sh prints how), e.g.
// `python3 -m http.server 8123 -d target/web`. URL_QUERY is appended to the
// page URL, e.g. 'seed=5' or 'seed=5&auto', after 'awake', which keeps the
// game going whatever the headless browser does with focus or sight (else
// it would pause). BASE_URL defaults to http://localhost:8123/. Needs
// Playwright (npm i playwright). CI runs it, with --phone --touch, before
// every Pages deploy. On the desktop the stage must be the whole page; it
// also checks that the '?' controls card never takes the keyboard from the
// game, and that F11 goes to full screen and back.
//
//   --phone      also load the page on touch screens, drawn at their real
//                device pixels: a phone held sideways (844x390 at 3x) and
//                upright (390x844), a notched one sideways (844x390 with
//                47/47/21 px safe-area insets), a 16:9 one (667x375 at 2x)
//                and a tablet (1024x768 at 2x). The stage must be a shape
//                the game fills edge to edge, at a CSS px or more to each
//                of its pixels; the thumb buttons must be there, at least
//                48 CSS px, and, like the corner buttons, off the stage:
//                beside it on a screen held sideways, below it upright.
//   --touch      with --phone, also press them: a forward press must move
//                the view, attack must work while forward is held, and the
//                weapon button must send its key
//   --only=A,B   with --phone, only these phone views (CI checks two: software
//                WebGL draws a phone's pixels slowly, some minutes a view)
//   --timeout=S  how long the game may take to draw (default 120 s)
//
// Screenshots: web-0.png (started), web-1.png (after W, W, Space), and
// web-<landscape|portrait|notch|small|tablet>-*.png with --phone.
const { chromium } = require('playwright');

const argv = process.argv.slice(2);
const flags = argv.filter((a) => a.startsWith('--'));
const [out, query = '', base = 'http://localhost:8123/'] = argv.filter((a) => !a.startsWith('--'));
const known = /^--(phone|touch|timeout=\d+|only=[a-z,]+)$/;
if (!out || flags.some((f) => !known.test(f))) {
  console.error('usage: node scripts/web-check.js OUT_DIR [URL_QUERY] [BASE_URL] [--phone] [--touch] [--only=VIEW,VIEW] [--timeout=SECONDS]');
  process.exit(2);
}
const touchChecks = flags.includes('--touch');
const phones = flags.includes('--phone') || touchChecks;
const only = (flags.find((f) => f.startsWith('--only=')) || '').split('=')[1];
const timeout = 1000 * Number((flags.find((f) => f.startsWith('--timeout=')) || '=120').split('=')[1]);

// Touch screens draw at their real device pixels: deviceScaleFactor alone
// leaves the canvas at CSS size in headless Chromium, so the game's picture
// would come out smaller than on a real phone. Each scale gets a browser
// with --force-device-scale-factor.
const touchScreen = (name, width, height, scale, insets) => ({
  name, prefix: `web-${name}`, touch: true, scale, insets,
  opts: { isMobile: true, hasTouch: true, deviceScaleFactor: scale, viewport: { width, height } },
});
const views = [
  { name: 'desktop', prefix: 'web', scale: 1, opts: { viewport: { width: 1280, height: 720 } } },
  ...(phones
    ? [
        touchScreen('landscape', 844, 390, 3),
        touchScreen('portrait', 390, 844, 3),
        touchScreen('notch', 844, 390, 3, { top: 0, left: 47, right: 47, bottom: 21 }),
        touchScreen('small', 667, 375, 2),
        touchScreen('tablet', 1024, 768, 2),
      ]
    : []),
];
if (only) {
  const wanted = only.split(',');
  const unknown = wanted.filter((w) => !views.some((v) => v.name === w));
  if (unknown.length) {
    console.error(`--only: no phone view called ${unknown.join(', ')}`);
    process.exit(2);
  }
  for (let i = views.length - 1; i > 0; i--) if (!wanted.includes(views[i].name)) views.splice(i, 1);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Pixel statistics of a screenshot region, worked out in a blank page:
// the share of the most common colour (16 levels per channel), and the mean
// difference from a second screenshot (0-255).
async function measure(helper, png, rect, other) {
  return helper.evaluate(
    async ({ a, b, rect }) => {
      const pixels = async (b64) => {
        const img = new Image();
        img.src = `data:image/png;base64,${b64}`;
        await img.decode();
        const c = document.createElement('canvas');
        c.width = rect.w;
        c.height = rect.h;
        const g = c.getContext('2d');
        g.drawImage(img, rect.x, rect.y, rect.w, rect.h, 0, 0, rect.w, rect.h);
        return g.getImageData(0, 0, rect.w, rect.h).data;
      };
      const p = await pixels(a);
      const q = b && (await pixels(b));
      const counts = new Map();
      let diff = 0;
      for (let i = 0; i < p.length; i += 4) {
        const k = ((p[i] >> 4) << 8) | ((p[i + 1] >> 4) << 4) | (p[i + 2] >> 4);
        counts.set(k, (counts.get(k) || 0) + 1);
        if (q) diff += Math.abs(p[i] - q[i]) + Math.abs(p[i + 1] - q[i + 1]) + Math.abs(p[i + 2] - q[i + 2]);
      }
      const n = p.length / 4;
      return { dominant: Math.max(...counts.values()) / n, diff: q ? diff / (3 * n) : 0 };
    },
    { a: png.toString('base64'), b: other ? other.toString('base64') : null, rect },
  );
}

// Where the game's picture sits. It fills the canvas, and so the stage,
// unless the canvas is narrower than 4:3 (then it is 320x240, whole-pixel
// scaled, with bars) or wider than 2.4:1 (bars at the sides): this is
// Canvas::for_window in crates/zrpg/src/screen.rs. With it, the thumbs'
// places and the buttons that lie over the stage (by more than a pixel).
const layout = () => {
  const c = document.getElementById('zrpg');
  const r = c.getBoundingClientRect();
  const stage = document.getElementById('stage').getBoundingClientRect();
  const pictureFor = (w, h) => {
    const even = (n) => 2 * Math.ceil(n / 2);
    const rows = (s) => even(Math.ceil(h / s));
    const cols = (s) => even(Math.ceil(w / s));
    const [scale] = [Math.max(1, Math.floor(h / 240)), Math.max(1, Math.ceil(h / 240))]
      .filter((s) => cols(s) >= 320)
      .sort((a, b) => Math.abs(rows(a) - 240) - Math.abs(rows(b) - 240) || a - b);
    if (!(w > 0 && h > 0) || w * 3 < h * 4 || !scale) {
      const fit = Math.min(w / 320, h / 240);
      return { width: 320, height: 240, scale: fit >= 1 ? Math.floor(fit) : Math.max(fit, 0.01) };
    }
    const height = rows(scale);
    return { width: Math.min(cols(scale), 2 * Math.floor(Math.floor((height * 12) / 5) / 2)), height, scale };
  };
  const picture = pictureFor(c.width, c.height);
  const css = r.width / c.width; // CSS px per canvas (device) pixel
  // Centred, and cut off at the canvas's edges (a pixel's worth at most).
  const w = Math.min(picture.width * picture.scale, c.width) * css;
  const h = Math.min(picture.height * picture.scale, c.height) * css;
  const view = {
    x: Math.round(r.x + (r.width - w) / 2),
    y: Math.round(r.y + (r.height - h) / 2),
    w: Math.round(w),
    h: Math.round(h),
  };
  const touch = document.getElementById('touch');
  const place = (b, code) => {
    const box = b.getBoundingClientRect();
    return { code, x: box.x + box.width / 2, y: box.y + box.height / 2, w: box.width, h: box.height };
  };
  const buttons = [...document.querySelectorAll('#touch [data-code]')].map((b) => place(b, b.dataset.code));
  const corner = [...document.querySelectorAll('#corner button')].filter((b) => !b.hidden).map((b) => place(b, b.id));
  const over = (b) =>
    Math.min(b.x + b.w / 2, stage.right) - Math.max(b.x - b.w / 2, stage.left) > 1 &&
    Math.min(b.y + b.h / 2, stage.bottom) - Math.max(b.y - b.h / 2, stage.top) > 1;
  const off = (b) => b.x - b.w / 2 < -1 || b.y - b.h / 2 < -1 || b.x + b.w / 2 > innerWidth + 1 || b.y + b.h / 2 > innerHeight + 1;
  const hit = (x, y) => document.elementFromPoint(x, y) === c;
  const round = (box) => [box.x, box.y, box.width, box.height].map((n) => Math.round(n * 10) / 10);
  return {
    view,
    picture,
    stage: round(stage),
    canvas: round(r),
    page: [innerWidth, innerHeight],
    // Bars: the picture is smaller than its canvas.
    bars: picture.width * picture.scale < c.width || picture.height * picture.scale < c.height,
    pixel: picture.scale * css, // CSS px to a pixel of the picture
    upright: innerHeight > innerWidth,
    buttons,
    covering: [...buttons, ...corner].filter(over).map((b) => b.code),
    offScreen: [...buttons, ...corner].filter(off).map((b) => b.code),
    // Beside the stage (or, upright, below it).
    apart: buttons.filter((b) => (innerHeight > innerWidth
      ? b.y - b.h / 2 < stage.bottom - 1
      : b.x + b.w / 2 > stage.left + 1 && b.x - b.w / 2 < stage.right - 1)).map((b) => b.code),
    touchShown: !!touch && !touch.hidden,
    clear: hit(view.x + view.w / 2, view.y + view.h / 2) && hit(view.x + view.w / 2, view.y + view.h * 0.85),
  };
};

async function check(browser, helper, { name, prefix, touch, insets, opts }) {
  const problems = [];
  const context = await browser.newContext(opts);
  const page = await context.newPage();
  // Software WebGL at a phone's 3x density draws a frame in seconds on a
  // busy CI runner, and a screenshot waits for one: give every step two
  // minutes rather than Playwright's thirty seconds.
  page.setDefaultTimeout(120000);
  // A notched phone's safe-area insets, as env(safe-area-inset-*) reports them.
  if (insets) await (await context.newCDPSession(page)).send('Emulation.setSafeAreaInsetsOverride', { insets });
  page.on('console', (m) => {
    const text = m.text();
    if (m.type() === 'error' || /panic|ERROR/.test(text)) problems.push(`console: ${text.slice(0, 300)}`);
    if (name === 'desktop' && text.startsWith('Recurrent build')) console.log(text);
  });
  page.on('pageerror', (e) => problems.push(`page error: ${e.message.slice(0, 300)}`));
  const t0 = Date.now();
  await page.goto(base + '?' + ['awake', query].filter(Boolean).join('&'));

  // The page reports its state on window.zrpg: loading, starting, running
  // (the game has drawn and the loading card is gone) or error.
  const state = await page
    .waitForFunction(() => window.zrpg && /^(running|error)$/.test(window.zrpg.state) && window.zrpg.state, null, {
      timeout,
      polling: 250,
    })
    .then((h) => h.jsonValue())
    .catch(() => 'timeout');
  const seconds = ((Date.now() - t0) / 1000).toFixed(1);
  const status = await page.evaluate(() => ({
    error: window.zrpg && window.zrpg.error,
    firstFrame: window.zrpg && window.zrpg.firstFrame,
    note: (document.getElementById('note') || {}).textContent,
  }));
  if (state === 'timeout') problems.push(`the game did not start within ${timeout / 1000} s (card: "${status.note}")`);
  else if (state === 'error') problems.push(`the page shows an error: ${status.error}`);
  else if (!status.firstFrame) problems.push('the page gave up waiting to see the game draw');
  await sleep(2000); // the card fades out; let a few frames settle
  let first = await page.screenshot({ path: `${out}/${prefix}-0.png`, scale: 'css' });

  if (state === 'running') {
    const where = await page.evaluate(layout);
    const area = { x: where.view.x + 4, y: where.view.y + 4, w: where.view.w - 8, h: where.view.h - 8 };
    // The place dithers in out of its own colour as a run starts: give it
    // a little while, frames being slow in software WebGL, before calling
    // the view blank.
    let { dominant } = await measure(helper, first, area);
    for (const t0 = Date.now(); dominant > 0.9 && Date.now() - t0 < 30000; ) {
      await sleep(2000);
      first = await page.screenshot({ path: `${out}/${prefix}-0.png`, scale: 'css' });
      ({ dominant } = await measure(helper, first, area));
    }
    const { w, h } = where.view;
    const { picture } = where;
    console.log(`${name}: running after ${seconds} s; stage ${where.stage[2]}x${where.stage[3]} at ${where.stage[0]},${where.stage[1]}; ` +
      `picture ${picture.width}x${picture.height} at ${picture.scale}x, ${w}x${h} CSS px; one colour covers ${(100 * dominant).toFixed(0)}% of it`);
    if (dominant > 0.9) problems.push(`the view is blank (${(100 * dominant).toFixed(0)}% one colour)`);
    if (where.canvas.join() !== where.stage.join()) problems.push(`the canvas (${where.canvas}) does not fill the stage (${where.stage})`);
    if (where.bars) problems.push(`the game leaves bars in a stage of ${where.stage[2]}x${where.stage[3]} (its picture: ${picture.width}x${picture.height} at ${picture.scale}x)`);

    if (!touch) {
      if (where.stage.join() !== [0, 0, ...where.page].join()) problems.push(`the stage (${where.stage}) is not the whole page`);
      await page.keyboard.press('KeyW');
      await sleep(600);
      await page.keyboard.press('KeyW');
      await sleep(600);
      await page.keyboard.press('Space');
      await sleep(150);
      await page.screenshot({ path: `${out}/${prefix}-1.png`, scale: 'css' });
      await keysAroundHelp(page, problems);
      await hiddenPageIsQuiet(page, problems);
      await fullScreenKey(page, problems);
    } else {
      if (!where.touchShown) problems.push('the thumb buttons are not shown on a touch screen');
      const small = where.buttons.filter((b) => b.w < 48 || b.h < 48).map((b) => b.code);
      if (small.length) problems.push(`thumb buttons under 48 px: ${small.join(', ')}`);
      if (!where.clear) problems.push('thumb buttons cover the middle of the view');
      if (where.covering.length) problems.push(`buttons over the stage: ${where.covering.join(', ')}`);
      if (where.offScreen.length) problems.push(`buttons off the screen: ${where.offScreen.join(', ')}`);
      if (where.apart.length) problems.push(`thumb buttons not ${where.upright ? 'below' : 'beside'} the stage: ${where.apart.join(', ')}`);
      if (where.pixel < 0.99) problems.push(`the picture's pixels are ${where.pixel.toFixed(2)} CSS px`);
      const codes = where.buttons.map((b) => b.code).join(' ');
      const wanted = 'KeyQ KeyW KeyE KeyA KeyS KeyD Space KeyV KeyZ KeyT Digit1';
      if (codes !== wanted) problems.push(`thumb buttons "${codes}", wanted "${wanted}"`);
      if (touchChecks && where.touchShown) await pressThumbs(context, page, helper, where, area, prefix, problems);
    }
  }
  await context.close();
  return problems.map((p) => `${name}: ${p}`);
}

// The '?' card must not take the keyboard from the game, which hears keys
// only on the focused canvas. Open it with the button and close it with
// Tab (the map key, which must not move focus on to a corner button), then
// open it again and close it with a click on the card: the next key must
// still reach the game.
async function keysAroundHelp(page, problems) {
  await page.evaluate(() => {
    window.checkKeys = [];
    document.getElementById('zrpg').addEventListener('keydown', (e) => window.checkKeys.push(e.code));
  });
  const look = () =>
    page.evaluate(() => ({
      open: /\bhelp\b/.test(document.getElementById('card').className),
      focused: document.activeElement === document.getElementById('zrpg'),
      keys: window.checkKeys.splice(0).join(' '),
    }));
  const help = await page.evaluate(() => {
    const r = document.getElementById('help').getBoundingClientRect();
    return [r.x + r.width / 2, r.y + r.height / 2];
  });
  const { width, height } = page.viewportSize();
  const seen = [];
  await page.mouse.click(...help);
  await sleep(200);
  seen.push(['the ? button', await look(), { open: true, focused: true, keys: '' }]);
  await page.keyboard.press('Tab');
  await sleep(200);
  seen.push(['Tab', await look(), { open: false, focused: true, keys: 'Tab' }]);
  await page.keyboard.press('Tab'); // the map off again
  await sleep(200);
  seen.push(['Tab again', await look(), { open: false, focused: true, keys: 'Tab' }]);
  await page.mouse.click(...help);
  await sleep(200);
  seen.push(['the ? button again', await look(), { open: true, focused: true, keys: '' }]);
  await page.mouse.click(width / 2, height / 2);
  await sleep(200);
  await page.keyboard.press('KeyQ');
  await sleep(200);
  seen.push(['a click on the card, then Q', await look(), { open: false, focused: true, keys: 'KeyQ' }]);
  const wrong = seen.filter(([, got, want]) => JSON.stringify(got) !== JSON.stringify(want));
  console.log(`  controls card: ${wrong.length ? 'keys go astray' : 'keys still reach the game'}`);
  for (const [what, got, want] of wrong) {
    problems.push(`after ${what}: card ${got.open ? 'open' : 'closed'}, canvas ${got.focused ? '' : 'not '}focused, ` +
      `keys "${got.keys}" (wanted ${want.open ? 'open' : 'closed'}, focused, "${want.keys}")`);
  }
}

// A hidden page draws no frames, so the game can't quiet itself: the page
// holds the sound, and lets it go on when it is looked at again.
async function hiddenPageIsQuiet(page, problems) {
  const states = () => page.evaluate(() => window.zrpg.sound().join(' '));
  const look = (away) =>
    page.evaluate((away) => {
      if (away) {
        Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
        Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
      } else {
        delete document.visibilityState;
        delete document.hidden;
      }
      document.dispatchEvent(new Event('visibilitychange'));
    }, away);
  const settle = async (want) => {
    for (let i = 0; i < 100 && !want(await states()); i++) await sleep(100);
    return want(await states());
  };
  const playing = (s) => /running/.test(s);
  if (!playing(await states())) return console.log('  hidden page: no sound here to quiet');
  await look(true);
  const quiet = await settle((s) => !playing(s));
  await look(false);
  const back = await settle(playing);
  console.log(`  hidden page: ${quiet ? 'quiet' : 'still sounding'}, then ${back ? 'heard again' : 'silent'}`);
  if (!quiet) problems.push('the sound plays on while the page is hidden');
  if (!back) problems.push('the sound does not come back with the page');
}

// F11 is full screen: the game swallows the key on its canvas, so the page
// answers it. Where the browser has no full screen to give (the corner
// button can't either), there is nothing to check.
async function fullScreenKey(page, problems) {
  const full = () => page.evaluate(() => !!document.fullscreenElement);
  // The change lands at the browser's next frames, and a full-screen canvas
  // under software WebGL takes seconds over each: wait up to twenty.
  const settle = async (want) => {
    for (let i = 0; i < 200 && (await full()) !== want; i++) await sleep(100);
    return (await full()) === want;
  };
  const shown = await page.evaluate(() => !document.getElementById('fs').hidden);
  if (!shown) return console.log('  full screen: not offered here');
  await page.keyboard.press('F11');
  if (await settle(true)) {
    await page.keyboard.press('F11');
    const back = await settle(false);
    console.log(`  full screen: F11 goes there${back ? ' and back' : ''}`);
    if (!back) problems.push('F11 did not leave full screen');
    return;
  }
  await page.click('#fs');
  if (!(await settle(true))) return console.log('  full screen: this browser gives none');
  problems.push('F11 did not go to full screen (the corner button did)');
  await page.click('#fs');
  await settle(false);
}

// Real touches through the DevTools protocol, one finger or two.
async function pressThumbs(context, page, helper, where, area, prefix, problems) {
  const cdp = await context.newCDPSession(page);
  const at = (code, id = 0) => {
    const b = where.buttons.find((x) => x.code === code);
    return { x: b.x, y: b.y, id };
  };
  const touch = (type, points) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points });
  await page.evaluate(() => {
    window.checkKeys = [];
    const c = document.getElementById('zrpg');
    for (const t of ['keydown', 'keyup']) c.addEventListener(t, (e) => window.checkKeys.push(`${t} ${e.code}`));
  });

  // The keys must reach the game: a step forward (or, facing a wall, a
  // turn) changes the view far more than idle frames do.
  const a = await page.screenshot({ scale: 'css' });
  await sleep(800);
  let before = await page.screenshot({ scale: 'css' });
  const idle = (await measure(helper, a, area, before)).diff;
  const enough = (diff) => diff > Math.max(8, 2.5 * idle);
  let moved = 0;
  let press = '';
  for (press of ['forward', 'turn right']) {
    const code = press === 'forward' ? 'KeyW' : 'KeyE';
    await touch('touchStart', [at(code)]);
    await sleep(300);
    await touch('touchEnd', [at(code)]);
    await sleep(1000);
    const after = await page.screenshot({ path: `${out}/${prefix}-1.png`, scale: 'css' });
    moved = (await measure(helper, before, area, after)).diff;
    if (enough(moved)) break;
    before = after;
  }
  console.log(`  thumbs: idle frames differ by ${idle.toFixed(1)}, a ${press} press by ${moved.toFixed(1)}`);
  if (!enough(moved)) problems.push('the view did not move when the thumb buttons were pressed');

  // Two fingers: hold forward, tap attack, let go of forward last.
  await page.evaluate(() => { window.checkKeys.length = 0; });
  await touch('touchStart', [at('KeyW', 0)]);
  await sleep(200);
  await touch('touchStart', [at('KeyW', 0), at('Space', 1)]);
  await sleep(120);
  await page.screenshot({ path: `${out}/${prefix}-2.png`, scale: 'css' });
  await touch('touchEnd', [at('Space', 1)]);
  await sleep(200);
  await touch('touchEnd', [at('KeyW', 0)]);
  await sleep(200);
  const keys = (await page.evaluate(() => window.checkKeys)).join(', ');
  const want = 'keydown KeyW, keydown Space, keyup Space, keyup KeyW';
  console.log(`  two fingers: ${keys}`);
  if (keys !== want) problems.push(`two-finger press sent "${keys}", wanted "${want}"`);

  // The weapon button: one tap, one key.
  await page.evaluate(() => { window.checkKeys.length = 0; });
  await touch('touchStart', [at('KeyT')]);
  await sleep(120);
  await touch('touchEnd', [at('KeyT')]);
  await sleep(200);
  const swap = (await page.evaluate(() => window.checkKeys)).join(', ');
  if (swap !== 'keydown KeyT, keyup KeyT') problems.push(`the weapon button sent "${swap}", wanted "keydown KeyT, keyup KeyT"`);
}

(async () => {
  const browsers = new Map(); // device scale factor -> browser
  const browserFor = async (scale) => {
    if (!browsers.has(scale)) {
      const args = ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'];
      if (scale !== 1) args.push(`--force-device-scale-factor=${scale}`);
      browsers.set(scale, await chromium.launch({ args }));
    }
    return browsers.get(scale);
  };
  const helper = await (await browserFor(1)).newPage();
  const problems = [];
  for (const view of views) problems.push(...(await check(await browserFor(view.scale), helper, view)));
  for (const browser of browsers.values()) await browser.close();
  console.log(problems.length ? `FAILED (${problems.length}):` : 'OK');
  problems.slice(0, 12).forEach((p) => console.log(`  ${p}`));
  process.exit(problems.length ? 1 : 0);
})();
