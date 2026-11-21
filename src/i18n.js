// Languages of the interface: src/i18n/<lang>.json, one text per key; '{name}' are placeholders, keys ending in
// '.one' / '.other' are singular and plural (tn). A missing text falls back to English, then to the key itself.
// A new language: add its JSON file and a line in LANGS.
const I18n = (() => {
  const LANGS = { de: 'Deutsch', en: 'English' };
  let dict = {}, fallback = {}, lang = 'en';
  const load = async (l) => { try { return await (await fetch(`i18n/${l}.json`)).json(); } catch (e) { return {}; } };
  // configured: language from config.json (empty: the Windows language, else English)
  const pick = (configured) => {
    if (configured && LANGS[configured]) return configured;
    const sys = (navigator.language || 'en').slice(0, 2).toLowerCase();
    return LANGS[sys] ? sys : 'en';
  };
  async function use(configured) {
    lang = pick(configured);
    if (!Object.keys(fallback).length) fallback = await load('en');
    dict = lang === 'en' ? fallback : await load(lang);
    document.documentElement.lang = lang;
    apply();
  }
  function t(key, p = {}) {
    const s = dict[key] ?? fallback[key] ?? key;
    return s.replace(/\{(\w+)\}/g, (m, k) => (k in p ? p[k] : m));
  }
  const tn = (key, n, p = {}) => t(`${key}.${n === 1 ? 'one' : 'other'}`, { n, ...p });
  // static texts of index.html: data-i18n (text), data-i18n-title, data-i18n-placeholder
  function apply(root = document) {
    root.querySelectorAll('[data-i18n]').forEach((e) => { e.textContent = t(e.dataset.i18n); });
    root.querySelectorAll('[data-i18n-title]').forEach((e) => { e.title = t(e.dataset.i18nTitle); });
    root.querySelectorAll('[data-i18n-placeholder]').forEach((e) => { e.placeholder = t(e.dataset.i18nPlaceholder); });
  }
  // error from the backend: 'err.<code>' or 'err.<code>|<path>' is translated, anything else shown as it is
  function err(e) {
    const m = /^(err\.\w+)(?:\|(.*))?$/s.exec(String(e));
    return m ? t(m[1], { path: m[2] ?? '' }) : String(e);
  }
  return { LANGS, use, t, tn, apply, err, get lang() { return lang; } };
})();
const t = I18n.t, tn = I18n.tn;
