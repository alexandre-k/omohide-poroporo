import { api } from '../api/client';
import { itemsLabel, lastDayLabel } from '../shared/sharedLink';
import type { FamilyMember, MomentItem, ShareSheetPayload } from '../types';

type Target = Parameters<typeof api.createShare>[0];

/** Makes a link and says what it gives away, or that there is none. Never throws. */
async function shareSheet(
  target: Target,
  words: { title: string; what: string; hint: string },
  thumbnails: ShareSheetPayload['thumbnails'],
): Promise<ShareSheetPayload> {
  try {
    const { url, expires_at } = await api.createShare(target);
    const until = `${lastDayLabel(expires_at)}まで`;
    return {
      title: words.title,
      subtitle: `リンクを知っている人は、LINEでログインすると${until}見られます。${words.hint}`,
      link: url,
      message: `${words.what}を共有します（${until}見られます）`,
      thumbnails,
    };
  } catch {
    return {
      title: words.title,
      subtitle: '共有リンクを作れませんでした。通信状況を確認して、もう一度お試しください。',
      link: null,
      message: '',
      thumbnails: [],
    };
  }
}

export function albumShareSheet(member: FamilyMember): Promise<ShareSheetPayload> {
  return shareSheet(
    { scope: 'album', target_ids: [member.id] },
    {
      title: `${member.shortName} のアルバムを共有`,
      // Goes to someone outside the family, so without the name.
      what: 'アルバム',
      hint: 'これから追加する写真も見られます。名前やコメントは相手に見えません。',
    },
    [],
  );
}

export function momentShareSheet(items: MomentItem[]): Promise<ShareSheetPayload> {
  const what = itemsLabel(items);
  return shareSheet(
    { scope: items.length === 1 ? 'moment' : 'bundle', target_ids: items.map((i) => i.id) },
    { title: `${what}を共有`, what, hint: '名前やコメントは相手に見えません。' },
    items.map((item) => ({ url: item.imageUrl, alt: item.title, type: item.type })),
  );
}
