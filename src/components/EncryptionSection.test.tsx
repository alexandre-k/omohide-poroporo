import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { EncryptionPanel } from './EncryptionSection';

const off = {
  available: true as const,
  enabled: false,
  converting: false,
  key: 'age1test',
  total: 10,
  encrypted: 0,
  left: 0,
  trouble: null,
};
const show = (status: Partial<Parameters<typeof EncryptionPanel>[0]['status']>) =>
  renderToStaticMarkup(
    <EncryptionPanel
      status={{ ...off, ...status }}
      busy={false}
      error={null}
      onToggle={() => undefined}
      onConvert={() => undefined}
    />,
  );

test('until it is turned on there is only the switch', () => {
  const html = show({});
  assert.ok(html.includes('aria-checked="false"'));
  assert.equal(html.match(/<button/g)?.length, 1);
});

test('older files are offered, not converted unasked', () => {
  assert.ok(show({ enabled: true, left: 8 }).includes('これまでの分も暗号化する'));
  assert.ok(show({ left: 3, encrypted: 3 }).includes('元の形に戻す'));
  assert.ok(show({ enabled: true, encrypted: 10 }).includes('すべて暗号化されています'));
});

test('it says how far it is, and why it does not go on', () => {
  const html = show({ enabled: true, converting: true, left: 4, trouble: 'space' });
  assert.ok(html.includes('あと4件') && html.includes('止める') && html.includes('空き容量'));
});
