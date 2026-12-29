import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { ReturnPage } from './ReturnPage';
import { findWayBack } from './wayBack';

const CALLBACK = 'album.test/api/auth/line/callback';

test("LINE's answer goes back to the browser the login started in", () => {
  assert.deepEqual(findWayBack('https://album.test/?return_to=safari#code=a%2Bb&state=safari-x'), {
    browser: 'Safari',
    url: `x-safari-https://${CALLBACK}?code=a%2Bb&state=safari-x&passed_on=1`,
  });
  assert.deepEqual(
    findWayBack('https://album.test/?return_to=chrome#error=access_denied&state=chrome-x'),
    {
      browser: 'Chrome',
      url: `googlechromes://${CALLBACK}?error=access_denied&state=chrome-x&passed_on=1`,
    },
  );
});

test('every other address opens the album as before', () => {
  for (const rest of ['', '?share=t', '?return_to=safari', '?return_to=evil#code=c&state=s']) {
    assert.equal(findWayBack(`https://album.test/${rest}`), null, rest);
  }
  const odd = findWayBack('https://album.test/?return_to=safari#state=s&next=//evil.test');
  assert.equal(odd?.url, `x-safari-https://${CALLBACK}?state=s&passed_on=1`);
});

test('one button leads back, and a link logs in right here', () => {
  const html = renderToStaticMarkup(
    <ReturnPage wayBack={{ browser: 'Safari', url: 'x-safari-https://album.test/' }} />,
  );
  assert.match(html, /<a href="x-safari-https:\/\/album.test\/"[^>]*>Safariに戻る<\/a>/);
  assert.match(html, /<a href="\/api\/auth\/line\/start"/);
});
