import {
  ApiError,
  api,
  changeError,
  type AlbumDeletionPreview,
  type ShareLink,
} from './api/client';
import type {
  DeleteRequest,
  FamilyMember,
  MomentItem,
  NotificationItem,
  People,
  Person,
} from './types';

const RETRY = '削除できませんでした。もう一度お試しください。';

/** Where a deleted photo's file goes, said the same way everywhere. */
function fileFate(storesInDrive: boolean): string {
  return storesInDrive
    ? 'アルバムには戻せません。元のファイルは Google ドライブのゴミ箱に30日間残り、そのあと完全に消えます。'
    : 'ファイルも完全に消え、元に戻すことはできません。';
}

function countLabel(photos: number, videos: number): string {
  return [photos > 0 && `写真${photos}枚`, videos > 0 && `動画${videos}本`]
    .filter(Boolean)
    .join('と');
}

/** Counts as done when someone else was faster. */
async function deleteOne(send: () => Promise<unknown>): Promise<void> {
  try {
    await send();
  } catch (err) {
    if (!(err instanceof ApiError && err.status === 404)) {
      throw new Error(changeError(err, RETRY));
    }
  }
}

/** Deletes one after the other. `onDeleted` hears of each, so a failure half way loses nothing. */
export function momentsDeletion(
  items: MomentItem[],
  notMine: number,
  albumNames: string[],
  storesInDrive: boolean,
  onDeleted: (id: string) => void,
): DeleteRequest {
  const videos = items.filter((m) => m.type === 'video').length;
  const count = countLabel(items.length - videos, videos);
  const what = items.length === 1 ? (videos ? 'この動画' : 'この写真') : count;
  const where =
    albumNames.length > 0
      ? `家族全員のタイムラインと、${albumNames.join('・')}のアルバムから消えます。`
      : '家族全員のタイムラインから消えます。';
  return {
    title: `${what}を削除しますか？`,
    details: [
      `${where}ハートとコメントも一緒に消えます。`,
      ...(notMine > 0 ? [`選んだうち${notMine}件はほかの人の投稿なので、削除されません。`] : []),
      fileFate(storesInDrive),
    ],
    confirmLabel: items.length === 1 ? '削除する' : `${items.length}件を削除`,
    run: async () => {
      const left = new Set(items.map((m) => m.id));
      for (const { id } of items) {
        try {
          await deleteOne(() => api.deleteMoment(id));
        } catch (err) {
          const done = items.length - left.size;
          if (done === 0) throw err;
          throw new Error(
            `${done}件を削除しましたが、残りの${left.size}件は削除できませんでした。`,
          );
        }
        left.delete(id);
        onDeleted(id);
      }
    },
  };
}

export function albumDeletion(
  member: FamilyMember,
  preview: AlbumDeletionPreview,
  storesInDrive: boolean,
  onDeleted: () => Promise<void>,
): DeleteRequest {
  const deleted = countLabel(preview.photos, preview.videos);
  return {
    title: `${member.shortName} のアルバムを削除しますか？`,
    details: [
      ...(deleted
        ? [
            `${member.shortName}だけが写っている${deleted}を、ハートやコメントと一緒に、家族全員のタイムラインからも削除します。`,
          ]
        : []),
      ...(preview.kept > 0
        ? [
            `ほかの人も写っている${preview.kept}件は消えません。このアルバムから外れるだけです。`,
          ]
        : []),
      ...(preview.share_links > 0
        ? [`このアルバムの共有リンク${preview.share_links}件は使えなくなります。`]
        : []),
      ...(deleted ? [fileFate(storesInDrive)] : []),
      `${member.shortName}の名前は空のアルバムとして残り、また写真を追加できます。`,
    ],
    confirmLabel: 'アルバムを削除',
    run: async () => {
      try {
        await api.deleteAlbum(member.id, preview.version);
      } catch (err) {
        if (err instanceof ApiError && err.status === 409) {
          throw new Error(
            '確認中にアルバムの内容が変わったため、何も削除していません。閉じて、もう一度確認してください。',
          );
        }
        throw new Error(changeError(err, RETRY));
      }
      await onDeleted();
    },
  };
}

/** Takes a person off the family list. No photo is deleted, here or in Drive. */
export function personRemoval(person: Person, onRemoved: (people: People) => void): DeleteRequest {
  const name = person.shortName;
  return {
    title: `${name}を家族から外しますか？`,
    details: [
      ...(person.joined
        ? [`${name}はすぐにログアウトされ、アルバムを見られなくなります。お知らせも届きません。`]
        : person.role === 'album'
          ? []
          : [`${name}は、このアルバムに参加できなくなります。`]),
      ...(person.leavesTraces
        ? [
            `写真や動画は、1件も消えません。${name}のアルバムと、写っている人としての名前だけが表示されなくなります。`,
            ...(person.joined ? [`${name}が投稿した写真やコメントは、名前と一緒に残ります。`] : []),
          ]
        : []),
      ...(person.shareLinks > 0
        ? [
            `${name}が作った共有リンクと、${name}のアルバムの共有リンク（合わせて${person.shareLinks}件）は使えなくなります。`,
          ]
        : []),
      person.leavesTraces
        ? 'あとから戻せます。共有リンク以外は、元どおりになります。'
        : 'まだ写真も参加の記録もないので、名前は残りません。必要になったら、また追加してください。',
    ],
    confirmLabel: '家族から外す',
    busyLabel: '外しています...',
    run: async () => onRemoved(await api.removePerson(person.id)),
  };
}

export function personRestoration(
  person: Person,
  onRestored: (people: People) => void,
): DeleteRequest {
  const name = person.shortName;
  return {
    title: `${name}を家族に戻しますか？`,
    details: [
      `${name}のアルバムと、写っている人としての名前が、また表示されます。`,
      ...(person.role === 'album'
        ? []
        : [`${name}は、前と同じLINEアカウントでまたログインできるようになります。`]),
    ],
    confirmLabel: '家族に戻す',
    busyLabel: '戻しています...',
    harmless: true,
    run: async () => onRestored(await api.restorePerson(person.id)),
  };
}

export function shareLinkDeletion(link: ShareLink, onDeleted: () => void): DeleteRequest {
  return {
    title: 'この共有リンクを削除しますか？',
    details: [
      `${shareLinkLabel(link)}（${link.createdLabel}に${link.createdByName}が作成）`,
      'リンクを受け取った人は、もう開けなくなります。元に戻すことはできません。',
      '写真・動画とアルバムは消えません。',
    ],
    confirmLabel: 'リンクを削除',
    run: async () => {
      await deleteOne(() => api.deleteShare(link.token));
      onDeleted();
    },
  };
}

export function shareLinkLabel(link: ShareLink): string {
  return link.albumName ? `${link.albumName} のアルバム` : `写真・動画 ${link.itemCount}件`;
}

export function notificationDeletion(
  notification: NotificationItem,
  onDeleted: () => void,
): DeleteRequest {
  return {
    title: 'このお知らせを削除しますか？',
    details:
      notification.kind === 'added'
        ? [
            '家族全員のお知らせ一覧から消えます。元に戻すことはできません。',
            `${notification.targetLabel}の${notification.mediaLabel}は消えません。`,
          ]
        : [
            'あなたのお知らせ一覧から消えます。元に戻すことはできません。',
            `${notification.kind === 'comment' ? 'コメント' : 'ハート'}と${notification.mediaLabel}は消えません。`,
          ],
    confirmLabel: '削除する',
    run: async () => {
      await deleteOne(() => api.deleteNotification(notification.id));
      onDeleted();
    },
  };
}
