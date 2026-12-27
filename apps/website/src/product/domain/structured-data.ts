import { AUTHOR, AUTHOR_SITE, DESCRIPTION, DOWNLOAD, SITE, SOURCE } from './facts'

/** Who and what this page is about, for search engines. */
export const structuredData = {
  '@context': 'https://schema.org',
  '@graph': [
    {
      '@type': 'WebSite',
      '@id': `${SITE}#website`,
      url: SITE,
      name: 'CaseControl',
      description: DESCRIPTION,
      inLanguage: 'en',
      publisher: { '@id': `${AUTHOR_SITE}#person` },
    },
    {
      '@type': 'SoftwareApplication',
      '@id': `${SITE}#app`,
      name: 'CaseControl',
      description: DESCRIPTION,
      url: SITE,
      image: `${SITE}og.png`,
      screenshot: `${SITE}app/panel.webp`,
      applicationCategory: 'UtilitiesApplication',
      operatingSystem: 'Windows 11',
      processorRequirements: 'x86-64',
      downloadUrl: DOWNLOAD,
      softwareHelp: SOURCE,
      license: 'https://spdx.org/licenses/GPL-2.0-or-later.html',
      isAccessibleForFree: true,
      offers: { '@type': 'Offer', price: 0, priceCurrency: 'EUR' },
      featureList: [
        'Colour, effect and brightness for all devices at once or for one',
        'Twelve effects that are the same on every device',
        'Profiles',
        'Devices as lamps in Home Assistant through MQTT',
        'Shows and closes other lighting programs that interfere',
      ],
      author: { '@id': `${AUTHOR_SITE}#person` },
      sameAs: [SOURCE],
    },
    {
      '@type': 'Person',
      '@id': `${AUTHOR_SITE}#person`,
      name: AUTHOR,
      url: AUTHOR_SITE,
      sameAs: ['https://github.com/mkj777'],
    },
  ],
}
