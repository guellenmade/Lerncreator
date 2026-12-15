import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const file = process.argv[2] || 'out/demo/index.html';
const html = readFileSync(file, 'utf8');

let failures = 0;
const checks = [];
function check(name, condition, detail = '') {
  checks.push({ name, ok: Boolean(condition), detail });
  if (!condition) {
    failures += 1;
  }
}

function dataBlock(source) {
  const start = source.indexOf('id="lern-data">');
  if (start === -1) {
    throw new Error('Datenblock id="lern-data" fehlt');
  }
  const from = start + 'id="lern-data">'.length;
  const to = source.indexOf('</script>', from);
  return source.slice(from, to);
}

function playerScript(source) {
  const blocks = [...source.matchAll(/<script>([\s\S]*?)<\/script>/g)];
  if (blocks.length !== 1) {
    throw new Error(`erwartet genau einen Player-Script-Block, gefunden: ${blocks.length}`);
  }
  return blocks[0][1];
}

const data = JSON.parse(dataBlock(html));
const script = playerScript(html);
const items = data.items;
const byStem = new Map(items.map((item) => [item.stem, item]));

check('Datenblock enthält Items', Array.isArray(items) && items.length >= 5, `${items.length} Items`);
check(
  'Datenblock ist frei von unescapten </',
  !dataBlock(html).includes('</'),
  'Escaping von </',
);
check('kein externer Verweis im HTML', !/https?:\/\//.test(html), 'offline');
check('lang-Attribut gesetzt', html.includes('<html lang="de">'), 'lang=de');

function createDom() {
  const elements = new Map();
  const ids = [...html.matchAll(/id="([^"]+)"/g)].map((match) => match[1]);
  for (const id of ids) {
    const classes = new Set();
    const classMatch = html.match(new RegExp(`id="${id}"[^>]*`));
    const element = {
      id,
      textContent: '',
      style: {},
      disabled: false,
      attributes: { 'data-armed': 'false' },
      listeners: {},
      addEventListener(type, handler) {
        (this.listeners[type] ||= []).push(handler);
      },
      click() {
        for (const handler of this.listeners.click || []) {
          handler({ preventDefault() {} });
        }
      },
      setAttribute(name, value) {
        this.attributes[name] = String(value);
      },
      getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name)
          ? this.attributes[name]
          : null;
      },
      classList: {
        add(...names) {
          for (const name of names) classes.add(name);
        },
        remove(...names) {
          for (const name of names) classes.delete(name);
        },
        contains(name) {
          return classes.has(name);
        },
        toggle(name, force) {
          const active = force === undefined ? !classes.has(name) : Boolean(force);
          if (active) {
            classes.add(name);
          } else {
            classes.delete(name);
          }
          return active;
        },
      },
    };
    const classAttr = classMatch ? classMatch[0].match(/class="([^"]*)"/) : null;
    if (classAttr) {
      for (const name of classAttr[1].split(/\s+/).filter(Boolean)) {
        classes.add(name);
      }
    }
    elements.set(id, element);
  }

  const documentListeners = {};
  const document = {
    getElementById(id) {
      return elements.get(id) || null;
    },
    addEventListener(type, handler) {
      (documentListeners[type] ||= []).push(handler);
    },
  };

  function press(key) {
    for (const handler of documentListeners.keydown || []) {
      handler({ key, preventDefault() {} });
    }
  }

  return { elements, document, press };
}

function createStorage(seed) {
  const map = new Map(seed || []);
  return {
    map,
    getItem(key) {
      return map.has(key) ? map.get(key) : null;
    },
    setItem(key, value) {
      map.set(key, String(value));
    },
    removeItem(key) {
      map.delete(key);
    },
  };
}

function boot(storage) {
  const dom = createDom();
  const dataEl = dom.document.getElementById('lern-data');
  dataEl.textContent = dataBlock(html);
  const sandbox = {
    document: dom.document,
    localStorage: storage,
    console,
    Math,
    JSON,
    Number,
    String,
    Boolean,
    Array,
    Object,
    Set,
    Map,
  };
  runInNewContext(script, sandbox);
  return dom;
}

function visible(dom, id) {
  const element = dom.document.getElementById(`screen-${id}`);
  return element ? !element.classList.contains('is-hidden') : false;
}

function text(dom, id) {
  const element = dom.document.getElementById(id);
  return element ? String(element.textContent) : '';
}

function currentItem(dom) {
  const stem = text(dom, 'stem');
  const item = byStem.get(stem);
  if (!item) {
    throw new Error(`angezeigter Stamm gehört zu keinem Item: "${stem}"`);
  }
  return item;
}

function optionLabel(dom, index) {
  return text(dom, `opt-${index}-label`);
}

function points(dom) {
  return Number(text(dom, 'points'));
}

const storage = createStorage();
let dom = boot(storage);

check('Startbildschirm ist sichtbar', visible(dom, 'start'), 'screen-start');
check('Fragebildschirm ist zunächst verborgen', !visible(dom, 'question'), 'screen-question');
check('Punkte starten bei 0', points(dom) === 0, `Punkte: ${points(dom)}`);

dom.document.getElementById('start-btn').click();
check('nach Start erscheint eine Frage', visible(dom, 'question'), 'screen-question');
const firstItem = currentItem(dom);
check('Aufgabentext ist gefüllt', firstItem.stem.length > 10, firstItem.stem.slice(0, 40));
check(
  'vier Optionen sind gefüllt',
  [0, 1, 2, 3].every((index) => optionLabel(dom, index).length > 0),
  [0, 1, 2, 3].map((index) => optionLabel(dom, index)).join(' | '),
);

const firstCorrect = firstItem.correct_index;
dom.press(String(firstCorrect + 1));
check(
  'Tastatur 1 bis 4 markiert die richtige Option',
  dom.document.getElementById(`opt-${firstCorrect}`).classList.contains('is-correct'),
  `Taste ${firstCorrect + 1}`,
);
check('Feedback wird eingeblendet', !dom.document.getElementById('feedback').classList.contains('is-hidden'), 'feedback');
check(
  'Feedback meldet Richtig',
  text(dom, 'feedback-title') === 'Richtig',
  `Titel: ${text(dom, 'feedback-title')}`,
);
check(
  'Erklärung wird angezeigt',
  text(dom, 'feedback-text') === firstItem.explanation,
  text(dom, 'feedback-text'),
);
check('Punkte nach erster richtiger Antwort', points(dom) === 10, `Punkte: ${points(dom)}`);
check(
  'Optionen sind nach der Antwort gesperrt',
  dom.document.getElementById('opt-0').disabled === true,
  'disabled',
);

dom.document.getElementById('next-btn').click();
check('Weiter zeigt die nächste Frage', visible(dom, 'question'), 'screen-question');

const secondItem = currentItem(dom);
const wrongIndex = (secondItem.correct_index + 1) % 4;
dom.document.getElementById(`opt-${wrongIndex}`).click();
check(
  'falsche Antwort heißt Fast, nicht falsch',
  text(dom, 'feedback-title') === 'Fast',
  text(dom, 'feedback-title'),
);
check('Punkte bleiben bei falscher Antwort', points(dom) === 10, `Punkte: ${points(dom)}`);
check('Serie wird zurückgesetzt', text(dom, 'streak') === '0', `Serie: ${text(dom, 'streak')}`);
dom.document.getElementById('next-btn').click();

let seenAgain = false;
let solvedCorrect = 1;
let guard = 0;
while (!visible(dom, 'reward') && guard < 60) {
  guard += 1;
  const item = currentItem(dom);
  if (item.id === secondItem.id) {
    seenAgain = true;
  }
  const before = points(dom);
  dom.document.getElementById(`opt-${item.correct_index}`).click();
  check(
    `richtige Antwort bringt Punkte (${item.id})`,
    points(dom) > before,
    `${before} -> ${points(dom)}`,
  );
  solvedCorrect += 1;
  dom.document.getElementById('next-btn').click();
}
check('falsch beantwortete Karte kommt erneut', seenAgain, 'Requeue');
check('Belohnungsbildschirm erscheint nach der Runde', visible(dom, 'reward'), `Schleifen: ${guard}`);
check(
  'Rundenpunkte stehen auf dem Belohnungsbildschirm',
  Number(text(dom, 'reward-round')) > 0,
  text(dom, 'reward-round'),
);
const pointsAfterRoundOne = points(dom);

dom.document.getElementById('again-btn').click();
check('Noch eine Runde startet eine neue Frage', visible(dom, 'question'), 'again-btn');

let guardTwo = 0;
while (!visible(dom, 'reward') && guardTwo < 80) {
  guardTwo += 1;
  const item = currentItem(dom);
  dom.document.getElementById(`opt-${item.correct_index}`).click();
  dom.document.getElementById('next-btn').click();
}
check('zweite Runde endet wieder im Belohnungsbildschirm', visible(dom, 'reward'), `Schleifen: ${guardTwo}`);

dom.document.getElementById('stop-btn').click();
check('Schluss für heute zeigt den Abschluss', visible(dom, 'bye'), 'screen-bye');
check(
  'Abschluss nennt die Gesamtpunkte',
  text(dom, 'bye-total') === String(points(dom)),
  text(dom, 'bye-total'),
);

dom.document.getElementById('home-btn').click();
check('Zurück zur Übersicht', visible(dom, 'start'), 'screen-start');

const pointsBeforeReload = points(dom);
const storedKeys = [...storage.map.keys()];
check('Fortschritt liegt im localStorage', storedKeys.includes('lernbau.v1'), storedKeys.join(','));

const reloaded = boot(storage);
check('nach Reload bleiben die Punkte', points(reloaded) === pointsBeforeReload, `${pointsBeforeReload} -> ${points(reloaded)}`);
check(
  'nach Reload ist eine Ansicht sichtbar',
  ['start', 'question', 'reward'].some((id) => visible(reloaded, id)),
  'Ansicht',
);

const sessionDom = boot(storage);
sessionDom.document.getElementById('start-btn').click();
const sessionItem = currentItem(sessionDom);
sessionDom.document.getElementById(`opt-${sessionItem.correct_index}`).click();
const pointsMidRound = points(sessionDom);
const midReload = boot(storage);
check('Reload mitten in der Runde zeigt eine Frage', visible(midReload, 'question'), 'screen-question');
check(
  'Punkte der beantworteten Karte überleben den Reload',
  points(midReload) === pointsMidRound,
  `${pointsMidRound} -> ${points(midReload)}`,
);
const nextAfterReload = currentItem(midReload);
midReload.document.getElementById(`opt-${nextAfterReload.correct_index}`).click();
check(
  'nach dem Reload ist die nächste Karte beantwortbar',
  !midReload.document.getElementById('feedback').classList.contains('is-hidden'),
  'feedback',
);

const resetButton = midReload.document.getElementById('reset-btn');
const pointsBeforeReset = points(midReload);
check('vor dem Reset sind Punkte vorhanden', pointsBeforeReset > 0, `Punkte: ${pointsBeforeReset}`);
resetButton.click();
check(
  'Reset verlangt eine Bestätigung',
  resetButton.getAttribute('data-armed') === 'true' && points(midReload) === pointsBeforeReset,
  resetButton.textContent,
);
resetButton.click();
check('Reset löscht die Punkte', points(midReload) === 0, `Punkte: ${points(midReload)}`);
check('Reset leert den localStorage', !storage.map.has('lernbau.v1'), [...storage.map.keys()].join(','));

const failed = checks.filter((entry) => !entry.ok);
for (const entry of checks) {
  console.log(`${entry.ok ? 'ok  ' : 'FAIL'} ${entry.name}${entry.detail ? ` [${entry.detail}]` : ''}`);
}
console.log(`\n${checks.length - failed.length} von ${checks.length} Prüfungen bestanden (${file}).`);
if (failed.length > 0) {
  process.exit(1);
}
