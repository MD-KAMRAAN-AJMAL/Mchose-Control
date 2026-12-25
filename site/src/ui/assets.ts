export function assetUrl(name: string): string {
  const base = import.meta.env.BASE_URL || '/';
  const normalizedBase = base.endsWith('/') ? base : `${base}/`;
  return `${normalizedBase}${name.replace(/^\/+/, '')}`;
}

export function logoUrl(): string {
  return assetUrl('logo.png');
}

export function repositoryUrl(): string {
  return 'https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control';
}

export function latestReleaseUrl(): string {
  return 'https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest';
}
