// Load the web build in headless Chromium (software WebGL2), play a few
// moves, save two screenshots and report console errors.
//
//   node scripts/web-check.js OUT_DIR [URL_QUERY] [BASE_URL]
//
// Serve target/web first (scripts/build-web.sh prints how), e.g.
// `python3 -m http.server 8123 -d target/web`. URL_QUERY is appended to the
// page URL, e.g. 'seed=5' or 'seed=5&auto', after 'awake', which keeps the
// game going whatever the headless browser does with focus or sight (else
// it would pause). BASE_URL defaults to http://localhost:8123/. Needs
// Playwright (npm i playwright); CI does not run this. Exits 1 if the page
// logged any error.
const { chromium } = require('playwright');

(async () => {
  const [out, query = '', base = 'http://localhost:8123/'] = process.argv.slice(2);
  if (!out) {
    console.error('usage: node scripts/web-check.js OUT_DIR [URL_QUERY] [BASE_URL]');
    process.exit(2);
  }
  const browser = await chromium.launch({
    args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'],
  });
  const page = await browser.newPage({ viewport: { width: 960, height: 720 } });
  const errors = [];
  page.on('console', (m) => {
    if (m.type() === 'error' || /panic|ERROR/.test(m.text())) errors.push(m.text().slice(0, 300));
  });
  page.on('pageerror', (e) => errors.push('pageerror: ' + e.message.slice(0, 300)));
  await page.goto(base + '?' + ['awake', query].filter(Boolean).join('&'));
  // Software WebGL is slow: give the wasm time to load and the first floor
  // time to build.
  await page.waitForTimeout(25000);
  await page.screenshot({ path: `${out}/web-0.png` });
  await page.keyboard.press('KeyW');
  await page.waitForTimeout(600);
  await page.keyboard.press('KeyW');
  await page.waitForTimeout(600);
  await page.keyboard.press('Space');
  await page.waitForTimeout(150);
  await page.screenshot({ path: `${out}/web-1.png` });
  console.log('errors:', errors.length);
  errors.slice(0, 8).forEach((e) => console.log(e));
  await browser.close();
  process.exit(errors.length ? 1 : 0);
})();
