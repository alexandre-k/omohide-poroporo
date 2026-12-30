import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import type { EncryptionCheck } from '../api/client';
import { EncryptionCheckPanel, findings } from './EncryptionCheckSection';

const files: EncryptionCheck['files'] = {
  total: 12,
  left: 0,
  same: 12,
  opens: 0,
  not_encrypted: 0,
  unread: 0,
  bad: 0,
  bad_files: [],
};
const good: EncryptionCheck = {
  everything: true,
  started_at: 1798594000,
  finished_at: 1798594800,
  waiting: false,
  keys: 'ok',
  backup: 'ok',
  backup_day: '2026-12-30',
  files,
};
const answers = (check: Partial<EncryptionCheck>) =>
  findings({ ...good, ...check }).map(({ answer }) => answer);
const show = (check: Partial<EncryptionCheck> | null) =>
  renderToStaticMarkup(
    <EncryptionCheckPanel
      check={check && { ...good, ...check }}
      busy={false}
      error={null}
      onStart={() => undefined}
      onStop={() => undefined}
    />,
  );

test('four times yes only when everything was found right', () => {
  assert.deepEqual(answers({}), ['yes', 'yes', 'yes', 'yes']);
  const html = show({});
  assert.ok(html.includes('2026年12月30日のバックアップ') && html.includes('1バイトも違い'));
  // What it cannot know is said together with the yes.
  assert.ok(html.includes('控えが正しいかは、ここではわかりません'));
});

test('a file without a record of the original is never called the same', () => {
  const check = { files: { ...files, same: 10, opens: 2 } };
  assert.deepEqual(answers(check), ['yes', 'yes', 'yes', 'unknown']);
  assert.ok(show(check).includes('2件は最後まで開けましたが'));
  assert.equal(answers({ files: { ...files, same: 11, unread: 1 } })[3], 'unknown');
});

test('one bad file turns the answer, also while it still runs', () => {
  const bad = {
    ...files,
    same: 3,
    left: 8,
    bad: 1,
    bad_files: [
      { moment_id: 'm-1', media_type: 'video', captured_at: 1798594000, found: 'damaged' },
    ] satisfies EncryptionCheck['files']['bad_files'],
  };
  assert.deepEqual(answers({ finished_at: null, files: bad }), ['yes', 'no', 'yes', 'no']);
  assert.ok(show({ files: bad }).includes('の動画：壊れているか'));
});

test('keys that are not right in Drive mean that nothing opens without the album', () => {
  for (const keys of ['missing', 'does_not_open', 'incomplete'] as const) {
    assert.deepEqual(answers({ keys }), ['no', 'no', 'yes', 'yes'], keys);
  }
  assert.deepEqual(answers({ keys: 'database_differs' }), ['no', 'yes', 'yes', 'yes']);
});

test('before anything is encrypted it says so', () => {
  const nothing = { ...files, total: 0, same: 0 };
  assert.deepEqual(answers({ keys: 'not_used', everything: false, files: nothing }), [
    'unknown',
    'yes',
    'yes',
    'unknown',
  ]);
  assert.ok(show({ keys: 'not_used', files: nothing }).includes('まだ何も暗号化していない'));
});

test('it shows how far it is and can be stopped', () => {
  const running = { finished_at: null, backup: null, files: { ...files, same: 5, left: 7 } };
  assert.deepEqual(answers(running), ['yes', 'running', 'running', 'running']);
  const html = show(running);
  assert.ok(html.includes('12件中5件') && html.includes('止める'));
  assert.ok(show({ ...running, waiting: true }).includes('うまくつながりません'));
  assert.ok(show({ files: { ...files, same: 5, left: 7 } }).includes('7件は確かめていません'));
  assert.ok(show(null).includes('すぐに確かめる'));
});
