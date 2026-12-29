import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import type { FamilyMember } from '../types';
import { WhoEditsTheFamily } from './MemberAlbumsScreen';

const owner = (shortName: string) => ({ shortName, isOwner: true }) as FamilyMember;

test('somebody who may not change the family reads whom to ask', () => {
  const html = renderToStaticMarkup(
    <WhoEditsTheFamily owners={[owner('はなこ'), owner('たろう')]} />,
  );
  assert.ok(html.includes('オーナー（はなこ、たろう）ができます'));
  assert.equal(renderToStaticMarkup(<WhoEditsTheFamily owners={[]} />), '');
});
