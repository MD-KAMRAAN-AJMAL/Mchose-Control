export function assetUrl(name: string): string {
  const base = import.meta.env.BASE_URL || '/';
  const normalizedBase = base.endsWith('/') ? base : `${base}/`;
  return `${normalizedBase}${name.replace(/^\/+/, '')}`;
}

export function logoUrl(): string {
  return assetUrl('logo.png');
}

const DEFAULT_REPOSITORY_URL = 'https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control';

export function repositoryUrl(): string {
  const configured = import.meta.env.VITE_REPOSITORY_URL?.trim();
  return (configured || DEFAULT_REPOSITORY_URL).replace(/\/+$/, '');
}

export function latestReleaseUrl(): string {
  return `${repositoryUrl()}/releases/latest`;
}
