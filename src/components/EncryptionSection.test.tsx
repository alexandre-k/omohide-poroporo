import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { EncryptionPanel } from './EncryptionSection';

const off = {
  available: true as const,
  enabled: false,
  converting: false,
  key: 'age1test',
  key_change: null,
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

test('older files need nothing from the owner', () => {
  const html = show({ enabled: true, converting: true, left: 8 });
  assert.ok(html.includes('あと8件') && html.includes('ゴミ箱に30日間'));
  assert.equal(html.match(/<button/g)?.length, 1);
  assert.ok(show({ enabled: true, encrypted: 10 }).includes('すべて暗号化されています'));
});

test('turned off, encrypted files stay until the owner wants them back', () => {
  assert.ok(show({ left: 3, encrypted: 3 }).includes('元の形に戻す'));
  const html = show({ converting: true, left: 2, encrypted: 2 });
  assert.ok(html.includes('あと2件') && html.includes('止める'));
});

test('it says why it does not go on', () => {
  const html = show({ enabled: true, converting: true, left: 4, trouble: 'space' });
  assert.ok(html.includes('空き容量'));
});

test('a change of the key says when the old one can go', () => {
  assert.ok(show({ enabled: true, key_change: 'running' }).includes('古い鍵は消さないで'));
  assert.ok(show({ enabled: true, key_change: 'done' }).includes('消してかまいません'));
  assert.ok(!show({ enabled: true }).includes('古い鍵'));
});
