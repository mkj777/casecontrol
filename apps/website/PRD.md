# PRD: the CaseControl website

Status: 2026-12-27, written before the site. The requirements marked with an id (`FR-…`, `NFR-…`) are what the tests in
`tests/` check; each test names the ids it covers.

## 1. Introduction

CaseControl has a repository and releases, but no page that shows what it does. Someone who looks for RGB software lands
on a README. The website at `casecontrol.maximiliankielholz.de` shows CaseControl at work, answers what people ask
before they install something like this, and leads to the download.

The page does not describe the effect of the app, it has it: a desk with the devices CaseControl drives stands behind the
page in 3D, and a copy of the real panel sets its light, with the app's own effects.

## 2. Goals

- A visitor knows within the first screen what CaseControl is, for which system, and where to get it.
- They can change the light themselves within one click.
- Nobody installs it for hardware it does not support: the supported devices are named, and so are the limits.
- Search engines and assistants get all of it without running JavaScript.
- The 3D background costs nobody the page: neither loading time nor a hot phone.

## 3. User stories

### US-001: See what it is

As someone looking for RGB software, I want to see at once what CaseControl is, so that I can decide whether to read on.

- [ ] The brand, one sentence that says what it is, the system it needs and the download are in the first screen, on a
      desktop (1440 x 900) and on a phone (390 x 844).

### US-002: Try the light

As a visitor, I want to use the panel, so that I know what the app feels like.

- [ ] Colour, effect, brightness and each device's switch change the 3D desk, the brand and the panel together.
- [ ] Everything works with the keyboard alone, and with a finger.

### US-003: Know whether my hardware works

As the owner of a PC, I want to read which devices are supported, so that I do not install it for nothing.

- [ ] The devices CaseControl was tested with are listed by their full names, with what can be controlled on each.
- [ ] It says what is known but untested, and what does not work.

### US-004: Trust it

As a careful user, I want to know what the program does to my PC, so that I can trust it.

- [ ] No ads, no telemetry, no kernel driver, no administrator rights, and which network access there is.
- [ ] The licence and the source are linked.

### US-005: Connect it to Home Assistant

As someone with Home Assistant, I want to know what I need and what I get.

- [ ] Three steps, what it needs (an MQTT broker, the MQTT integration), and that it is off by default.

### US-006: Get it

As a visitor, I want the current version, not an old one.

- [ ] Every download button leads to the newest release, without a version in the link.

## 4. Functional requirements

Content (it is in the delivered HTML, also without JavaScript):

- **FR-1** There is exactly one `h1`. It has the brand and says what CaseControl is.
- **FR-2** The first screen has a link "Download for Windows" to `https://github.com/mkj777/CaseControl/releases/latest`
  and names Windows 11. There is never a second download button on the same screen: the bar at the top appears when the
  one of the first screen has been scrolled past, and leaves when the one at the end comes into view.
- **FR-3** All twelve effects are listed by the names of the app.
- **FR-4** The five tested devices are listed: MSI MAG B650 TOMAHAWK WIFI, Wooting 60HE (ARM), Logitech G560, Logitech PRO
  Wireless, NVIDIA GeForce RTX 5080 Founders Edition. The page says that these are the ones it was tested on, not the only
  ones it is meant for, what else the drivers know, and asks owners of other RGB hardware to report it: a button leads to
  the form for a new issue about a device (`.github/ISSUE_TEMPLATE/device.yml`).
- **FR-5** The page says: no ads, no telemetry, no kernel driver, no administrator rights.
- **FR-6** The page explains Home Assistant in three steps and says that it is off by default.
- **FR-7** The page answers the common questions, visible or in native `details`.
- **FR-8** The footer links the source, the licence, the imprint and the privacy notice.
- **FR-9** Pictures of the real app with sample data are shown, with alternative texts and fixed sizes.

The panel:

- **FR-10** On a wide screen the panel is open in the first screen. On a narrow one, and on a low one where it would
  cover the brand, a button opens it.
- **FR-11** Choosing an effect in the panel or in the list of effects changes both and the desk.
- **FR-12** Choosing a colour (disc, quick colours, hex field) ends the effect and shows the colour.
- **FR-13** Brightness and the switches act on what is chosen: everything or one device.
- **FR-14** Undo takes the last change back.
- **FR-15** The icon in the corner opens and closes the panel everywhere on the page; Escape closes it and gives the
  focus back to the icon.
- **FR-16** The graphics card is white, as in reality: it takes brightness, not colour.
- **FR-17** The effects are the ones of the app: `cc-core` and the website calculate the same colours for the same time.

The background:

- **FR-20** The 3D code is loaded after the page is usable, and it runs beside the page, not in its thread.
- **FR-21** With reduced motion nothing moves by itself: the desk stands still and shows the still colours of an effect.
- **FR-22** Without WebGL, with data saving, or when the device is too slow, a picture of the desk takes its place, and
  the page works the same.
- **FR-23** It stops while it cannot be seen: other tab, or covered by the page.
- **FR-24** It is hidden from assistive technology and never takes a click.

Search:

- **FR-30** Title (at most 60 characters), description (at most 160), canonical address, language, Open Graph and
  Twitter card with a picture of 1200 x 630.
- **FR-31** JSON-LD with `WebSite`, `SoftwareApplication` (free, Windows 11, download address, licence) and `Person` as
  author. Only facts; no ratings, no numbers of users.
- **FR-32** `robots.txt` lets search in and names the sitemap; `sitemap.xml` has the page.
- **FR-33** An address that does not exist answers 404 with a page that leads back.
- **FR-34** Headings go down without gaps.

## 5. Non-functional requirements

- **NFR-1** Lighthouse, mobile and desktop: performance at least 90, accessibility, best practices and SEO 100.
- **NFR-2** Lighthouse: LCP at most 2.5 s (mobile), CLS at most 0.05, total blocking time at most 200 ms.
- **NFR-3** No WCAG 2.2 A or AA violation that axe finds, with the panel open and closed.
- **NFR-4** No horizontal scrolling from 320 px width on.
- **NFR-5** The page talks to no other server: no cookies, no analytics, no fonts or scripts from elsewhere.
- **NFR-6** No error in the console, under the content security policy the site is delivered with.
- **NFR-7** Everything can be reached and used by keyboard, with a visible focus.
- **NFR-8** The script the page needs before the 3D part is at most 170 kB compressed.

## 6. Non-goals

- No German version: the app is in English only.
- No blog, no pages for single keywords, no comparison with other programs.
- No account, no form, no newsletter, no statistics.
- No version number on the page: it would be old after the next release.

## 7. Design

- **The lights are the only colour**, as in the app (`docs/design-system.md`). The page is black, white and grey; colour
  comes from the desk, the panel and what they shine on.
- **The brand is a lamp.** "CaseControl" stands across the first screen behind the case and shows the chosen light.
- **The panel lives next to a clock**, in the lower right corner, as it does in Windows.
- **One big movement:** the lights come on when the page is there, and the camera goes round the desk while scrolling.
  Everything else stays quiet.
- **Lights on:** what is meant for reading stands on a light ground, which covers the desk (and stops it).
- **Icons** are drawn for this page and move once when they come into view and when they are pointed at. No icon library.

## 8. Technical notes

- Vite, React, Tailwind CSS with the app's tokens, Base UI for the controls, three.js in a worker with an
  `OffscreenCanvas`. Prerendered to static files, delivered by Vercel.
- Domain-driven: `src/lighting` (colours, effects, the devices' light), `src/showroom` (the desk), `src/product` (what is
  said about CaseControl). In each, `domain` knows nothing of React, three.js or the browser. A test keeps that so.
- Checked by `bash scripts/check.sh website`, here and in CI.

## 9. Success

- The download can be reached with one click from every part of the page.
- Search engines index the page with the title and description of this repository.

## 10. Decided without asking

The task came with a brief, so the questions of the PRD template were answered from it: one page instead of several,
English, imprint and privacy notice linked from the owner's main site, `apps/website` as its place.
