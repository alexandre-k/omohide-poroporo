import { useState } from 'react';
import { Icon } from '../components/Icon';

interface SharedPictureProps {
  src: string;
  alt: string;
  className: string;
  /** Said in place of a picture that does not load. */
  failedText?: string;
}

/** An album can hold hundreds of pictures, so each one loads when it comes near the screen. */
export function SharedPicture({ src, alt, className, failedText }: SharedPictureProps) {
  const [failed, setFailed] = useState(false);
  if (failed) {
    return (
      <span className={`flex flex-col items-center justify-center gap-gutter-sm ${className}`}>
        <Icon name="photo" size={28} className="opacity-60" />
        {failedText && <span className="font-body text-body-md">{failedText}</span>}
      </span>
    );
  }
  return (
    <img src={src} alt={alt} loading="lazy" onError={() => setFailed(true)} className={className} />
  );
}
