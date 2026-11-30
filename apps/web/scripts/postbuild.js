import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const assetsDir = path.join(__dirname, '../dist/client/assets');
const distClientDir = path.join(__dirname, '../dist/client');

const files = fs.readdirSync(assetsDir);
const indexJs = files.find(f => f.startsWith('index-') && f.endsWith('.js'));
const cssFile = files.find(f => f.endsWith('.css'));

if (!indexJs) {
  console.error('Could not find index JS file in dist/client/assets');
  process.exit(1);
}

const cssTag = cssFile ? `<link rel="stylesheet" href="/assets/${cssFile}" />` : '';

const html = `<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>aero-browser</title>
    ${cssTag}
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/assets/${indexJs}"></script>
  </body>
</html>`;

fs.writeFileSync(path.join(distClientDir, 'index.html'), html);
console.log(`Generated index.html referencing /assets/${indexJs}`);
