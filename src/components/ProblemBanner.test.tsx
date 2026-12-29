import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { ProblemList } from './ProblemBanner';

const problem = {
  id: 'drive',
  title: 'Google Driveとの接続が切れました',
  happened: '受け付けていません。',
  means: '消えていません。',
  fix: '入れ替えてください。',
  help_url: 'https://help.test/#fix',
};

test('a problem shows its title, what it means and how to fix it', () => {
  const html = renderToStaticMarkup(<ProblemList problems={[problem]} />);
  for (const text of Object.values(problem).slice(1)) assert.ok(html.includes(text), text);
});

test('nothing shows when all is well', () => {
  assert.equal(renderToStaticMarkup(<ProblemList problems={[]} />), '');
});
