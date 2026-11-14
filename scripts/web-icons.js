// Render web/icon.svg into the PNG icons the page and its manifest list:
// icon-180.png (iOS home screen), icon-192.png and icon-512.png (manifest),
// and icon-maskable-512.png (Android's shaped icons: the arch shrunk into
// the safe circle). The PNGs are square and full-bleed (the platforms round
// or mask them themselves), so the SVG's rounded corners are dropped here.
//
//   node scripts/web-icons.js
//
// Needs Playwright (npm i playwright). Re-run after editing icon.svg and
// commit the PNGs; the build only copies them.
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const web = path.join(__dirname, '..', 'web');

(async () => {
  const square = fs
    .readFileSync(path.join(web, 'icon.svg'), 'utf8')
    .replace(/(<rect id="ground"[^>]*?) rx="[^"]*"/, '$1');
  // The safe zone is the centre circle of 80% diameter; a wider view box
  // shrinks the art to 78% and the page's matching colour fills the rest.
  const maskable = square.replace('viewBox="0 0 64 64"', 'viewBox="-9 -9 82 82"');
  const icons = [
    ['icon-180.png', 180, square],
    ['icon-192.png', 192, square],
    ['icon-512.png', 512, square],
    ['icon-maskable-512.png', 512, maskable],
  ];
  const browser = await chromium.launch();
  for (const [name, size, svg] of icons) {
    const page = await browser.newPage({ viewport: { width: size, height: size } });
    const sized = svg.replace('<svg ', `<svg width="${size}" height="${size}" `);
    await page.setContent(
      `<style>html,body{margin:0;background:#0d0b08}svg{display:block}</style>${sized}`,
    );
    const file = path.join(web, name);
    await page.screenshot({ path: file });
    await page.close();
    console.log(`${file} (${fs.statSync(file).size} bytes)`);
  }
  await browser.close();
})();
