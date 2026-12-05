import DOMPurify from 'dompurify';
import hljs from 'highlight.js/lib/core';
import bash from 'highlight.js/lib/languages/bash';
import css from 'highlight.js/lib/languages/css';
import html from 'highlight.js/lib/languages/xml';
import javascript from 'highlight.js/lib/languages/javascript';
import json from 'highlight.js/lib/languages/json';
import markdown from 'highlight.js/lib/languages/markdown';
import python from 'highlight.js/lib/languages/python';
import sql from 'highlight.js/lib/languages/sql';
import typescript from 'highlight.js/lib/languages/typescript';
import yaml from 'highlight.js/lib/languages/yaml';
import { marked, Renderer } from 'marked';

for (const [name, grammar] of Object.entries({ bash, css, html, javascript, json, markdown, python, sql, typescript, yaml })) {
  hljs.registerLanguage(name, grammar);
}

const renderer = new Renderer();
renderer.code = ({ text, lang }) => {
  let highlighted;
  if (lang && hljs.getLanguage(lang)) {
    highlighted = hljs.highlight(text, { language: lang, ignoreIllegals: true }).value;
  } else {
    highlighted = hljs.highlightAuto(text).value;
  }
  const languageClass = lang ? ` language-${lang.replace(/[^a-zA-Z0-9_-]/g, '')}` : '';
  return `<div class="code-block"><button type="button" class="copy-code-button">Copy</button><pre><code class="hljs${languageClass}">${highlighted}</code></pre></div>`;
};

marked.setOptions({ renderer, gfm: true, breaks: true });

export function renderMarkdown(source) {
  return DOMPurify.sanitize(marked.parse(source || ''), { USE_PROFILES: { html: true } });
}
