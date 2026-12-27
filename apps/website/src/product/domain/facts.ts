// What is said about CaseControl. Everything here is taken from the README, docs/ and the code of the app.

export const SITE = 'https://casecontrol.maximiliankielholz.de/'
export const SOURCE = 'https://github.com/mkj777/CaseControl'
/** The newest release, whatever its version is. */
export const DOWNLOAD = `${SOURCE}/releases/latest`
/** The form for an issue about a device: .github/ISSUE_TEMPLATE/device.yml. */
export const REPORT_DEVICE = `${SOURCE}/issues/new?template=device.yml`
export const LICENCE = `${SOURCE}/blob/main/LICENSE`
export const AUTHOR = 'Maximilian Kielholz'
export const AUTHOR_SITE = 'https://www.maximiliankielholz.de/'

export const TITLE = 'CaseControl: RGB lighting control for Windows 11'
export const DESCRIPTION =
  'Set the colours of your PC from one small panel next to the clock. Twelve effects, Home Assistant, no ads, no telemetry. Free and open source for Windows 11.'

export const TESTED_DEVICES = [
  {
    id: 'mainboard',
    name: 'MSI MAG B650 TOMAHAWK WIFI',
    what: 'Fans and strips on its two ARGB headers, LED by LED. Its two RGB headers as one lamp each.',
  },
  {
    id: 'gpu',
    name: 'NVIDIA GeForce RTX 5080 Founders Edition',
    what: 'Its light is white, so CaseControl sets how bright it is.',
  },
  { id: 'keyboard', name: 'Wooting 60HE (ARM)', what: 'Every key on its own.' },
  { id: 'mouse', name: 'Logitech PRO Wireless', what: 'Its light, through the LIGHTSPEED receiver.' },
  { id: 'speakers', name: 'Logitech G560', what: 'Front and back, left and right: four zones.' },
] as const

export const HOME_ASSISTANT_STEPS = [
  {
    title: 'Have an MQTT broker',
    text: 'Mosquitto, for example, in your own network, and the MQTT integration in Home Assistant.',
  },
  {
    title: 'Switch it on in CaseControl',
    text: 'Open the settings, switch on Home Assistant and enter the address, the user and the password of the broker.',
  },
  {
    title: 'Find your lamps',
    text: 'Every device appears by itself as a lamp with colour, brightness and the twelve effects.',
  },
] as const

export const QUESTIONS = [
  {
    question: 'Is CaseControl free?',
    answer:
      'Yes. It is open source under the GNU General Public License, version 2 or later. There is no paid version and no account.',
  },
  {
    question: 'Does it work with my RGB hardware?',
    answer:
      'It was tested on five devices, and its drivers know more MSI mainboards and GeForce RTX cards that nobody has tried yet. If you have one of those or something else, open an issue on GitHub: that is how more devices get tested and connected.',
  },
  {
    question: 'What does it change on my PC?',
    answer:
      'It installs for your user only, without administrator rights and without a kernel driver. Windows asks for permission only when you want something that needs it, such as colours before you sign in or closing another program’s service.',
  },
  {
    question: 'Does it go online?',
    answer:
      'To look for a new version on GitHub, after the start and every six hours. Updates are signed and checked before they are installed. If you switch on Home Assistant, it also talks to your own broker. Nothing else.',
  },
  {
    question: 'What happens to my lights when I quit?',
    answer:
      'Every device gets its own lighting back. When you shut down or restart Windows, the colours stay as they are.',
  },
  {
    question: 'Can the colours be there before I sign in?',
    answer:
      'Yes, if you switch on “Apply colours before sign-in”. The mainboard and the G560 can also store colours themselves, so they light up from power-on.',
  },
  {
    question: 'Do I have to uninstall iCUE, G HUB or SignalRGB?',
    answer:
      'No, but two programs that light the same device get in each other’s way. CaseControl shows which ones do, and closes them if you want.',
  },
  {
    question: 'Does it work next to FanControl?',
    answer: 'Yes. CaseControl shares the devices it opens and leaves fans and sensors alone.',
  },
  {
    question: 'Does it run on Windows 10 or Linux?',
    answer:
      'It is made for Windows 11 on 64-bit PCs with Intel or AMD processors. There is no version for Linux or macOS.',
  },
] as const
