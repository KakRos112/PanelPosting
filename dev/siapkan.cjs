// Salin pengaturan panel asli ke data dev, sekali saja. Cookies dan login Chrome tidak ikut disalin.
const fs = require('fs');
const path = require('path');
const from = path.join(__dirname, '..', 'data', 'state.json');
const to = path.join(__dirname, '..', 'data-dev', 'state.json');
if (!fs.existsSync(to) && fs.existsSync(from)) {
  const data = JSON.parse(fs.readFileSync(from, 'utf8'));
  data.postings = (data.postings || []).filter((p) => !['waiting', 'running', 'publishing'].includes(p.status));
  fs.mkdirSync(path.dirname(to), { recursive: true });
  fs.writeFileSync(to, JSON.stringify(data, null, 2));
  console.log('Data dev disalin dari panel asli.');
}
