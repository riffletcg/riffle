# Decisions

This page records the decisions behind what Riffle does about game rules, its products' behaviour, publishers' rights, privacy, and money: each decision, why it was made, and the sources it rests on. The decisions were researched and made on 2026-12-08. The rule throughout was to do first what is lawful and safe, then what most players expect: where a publisher has a written rule, Riffle follows it; where a well-known tool has settled what players expect, Riffle matches it; where neither speaks, Riffle follows published engineering practice.

A decision can be reversed when better evidence comes, and a change is recorded here. The [changelog](../../CHANGELOG.md) says when each one reached the code. Nothing on this page is legal advice.

## What stays off until a person acts

Some features need a step only a person can take, because it is a contract, a filing, or a signature in the owner's own name. Until that step is done, the feature stays off, and Riffle says so where a reader would look for it.

| Stays off | Until |
|---|---|
| Lists, profiles, overlays, and custom items shown to other people (the public-content switch) | a copyright agent is registered with the US Copyright Office |
| Email: sign-in links and notices by email (sign-in is by passkey meanwhile) | an account with the mail provider, Amazon SES, is open and its data processing terms accepted |
| Accounts for the public | a representative for the EU and the UK is appointed, the UK's illegal-content risk assessment is done, and a lawyer has read the privacy notice and the terms |
| The full text of the publishers' rules documents | each publisher agrees in writing |
| Star Wars: Legion | Atomic Mass Games and Lucasfilm both agree in writing |
| Suggestions made by a language model | a provider is named in the consent |
| Payment, checkout, and point of sale in the service | a company exists and a payment provider is contracted |

## Publishers' rules and rights

### The text of the rules documents

**Decision.** Riffle does not republish the text of Wizards of the Coast's or Legend Story Studios' rules documents. The rules pages show each document's section numbers, headings, and glossary terms, each linked to the publisher's own file, with Riffle's own explanations and tools around them. Neither publisher's site is read by a program: a person downloads each new version by hand and hands it to Riffle ([Add a rules document](../how-to/add-a-rules-document.md)). For Flesh and Blood, the input is the plain-text comprehensive rules the studio publishes. No FAQ or release notes feed rules questions until a publisher permits its text. The full text is shown only once a publisher agrees in writing.

**Why.** Wizards' Fan Content Policy excludes "the verbatim copying and reposting of Wizards' IP", even when the copy is free, and its general terms forbid "agents, robots, scripts, or spiders" on its websites. Legend Story Studios' site terms forbid incorporating its contents, the rules included, into another work. Section numbers and headings are the least Riffle can show while still linking every rule, and a person downloading a published file is ordinary reading.

**Sources.** [Wizards' Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy); [Wizards' terms](https://company.wizards.com/en/legal/terms); [Magic's rules](https://magic.wizards.com/en/rules); [Flesh and Blood's rules](https://rules.fabtcg.com/); [Legend Story Studios' terms](https://fabtcg.com/resources/terms-of-service/).

### Legend Story Studios' notice

**Decision.** While no page shows a Flesh and Blood card picture, the notice reads: "Flesh and Blood is a trademark of Legend Story Studios. Riffle is not affiliated with, endorsed by, or sponsored by Legend Story Studios." When pictures are shown, "© Legend Story Studios" is added beside them. The playtest page shows the notice of the game being played.

**Why.** The studio's asset terms ask for its copyright line wherever its card images are used, and saying so on a site that shows none would be untrue. A not-affiliated line is what other Flesh and Blood fan sites carry.

**Sources.** [Legend Story Studios' terms for licensed assets](https://fabtcg.com/resources/terms-use-licensed-assets/).

### Living Legend points

**Decision.** Riffle holds Flesh and Blood's Living Legend points as data: one number for each hero, with its date and a link to the studio's page. A person enters them from that page; no program reads the studio's site.

**Why.** The points are facts the studio publishes, and facts are not protected by copyright in the United States. Entering them by hand keeps within the site's terms.

**Sources.** [The studio's Living Legend page](https://fabtcg.com/resources/rules-and-policy-center/living-legend/); [Feist Publications v. Rural Telephone Service, 499 U.S. 340 (1991)](https://supreme.justia.com/cases/federal/us/499/340/).

### Star Wars: Legion

**Decision.** Legion stays switched off on the website and absent from the apps until Atomic Mass Games and Lucasfilm both agree in writing. The code stays.

**Why.** Atomic Mass Games' policy says it cannot allow its intellectual property in software applications of any kind, and it sends questions about licensed properties such as Star Wars to the owner of the licence.

**Sources.** [Atomic Mass Games' IP policy](https://www.atomicmassgames.com/ippolicy/).

### Win rates from Magic Online's results

**Decision.** No match win rate, matchup table, or tier is made from Magic Online's results, on the website or in any release. A source's definition says this with `win_rates = false`. Win rates from sources whose terms allow them are shown.

**Why.** In 2015 Wizards asked MTGGoldfish to remove the matchup win percentages it made from Magic Online, and the large metagame sites show Magic Online's shares and nothing more today. In 2026 Wizards briefly cut Challenge decklists, saying Magic Online data was overrepresented in aggregators, which shows it still watches how the data is used.

**Sources.** [Hipsters of the Coast on the 2015 request](https://www.hipstersofthecoast.com/2015/11/wwl-solving-standard/); [MTGGoldfish's Modern metagame](https://www.mtggoldfish.com/metagame/modern); [MTGTop8's Magic Online page](https://www.mtgtop8.com/format?f=MO); [Magic Online's 2026 notice](https://www.mtgo.com/news/reversing-decklist-changes-02202026).

### The companion's guess at an Arena opponent's deck

**Decision.** The desktop companion may guess an Arena opponent's deck, from the cards the opponent has shown this game and the person's own past games this session. It is off by default, and its setting says: "Some tournaments forbid tools like this. Turn it off when you play in one." It is never offered for Legends of Runeterra.

**Why.** The Digital Infraction Procedure Guide allows deck tracking in online events as long as it gives no information the game client does not, and cards an opponent has shown are in the client. Off by default leaves the choice, and the tournament question, with the player.

**Sources.** [The Digital Infraction Procedure Guide, annotated](https://blogs.magicjudges.org/rules/?p=9623).

### Licences of the datasets and game records

**Decision.** Riffle's own contribution to every dataset is under CC BY 4.0, and every column taken from a source names its origin and that source's terms. Every game record the rules engine writes carries the same licence, set by Riffle and not by the player.

**Why.** CC BY 4.0 covers database rights as well as copyright, so it works for readers in the EU, and its attribution is what lets a release be cited. One licence for records and datasets keeps a record's terms from changing on its way into a release, and a choice of licence is a question most players cannot answer.

**Sources.** [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode).

### The apps in Apple's and Google's stores

**Decision.** Beside the AGPL, Riffle grants an additional permission under section 7 of that licence: the code in `ios/`, `android/`, `core/`, and `engine/` may be conveyed through Apple's App Store and Google Play under the stores' terms. The text is [COPYING.stores](../../COPYING.stores), and every contribution is made under it, as [CONTRIBUTING.md](../../CONTRIBUTING.md) says.

**Why.** The Free Software Foundation has held that Apple's terms conflict with the GPL family. Nextcloud's and Signal's apps carry the same kind of permission. It binds only code whose authors grant it, so contributors grant it from their first contribution.

**Sources.** [The FSF on app store compliance](https://www.fsf.org/news/2010-05-app-store-compliance); [Nextcloud's permission](https://raw.githubusercontent.com/nextcloud/ios/master/COPYING.iOS); [Signal's permission](https://github.com/signalapp/libsignal-protocol-c/blob/master/README.md).

### Publisher name and copyright line

**Decision.** The apps, the companion, and their store listings name the publisher as "Riffle", with the copyright line "© 2026 the Riffle contributors". The owner's legal name appears only where a store requires it.

**Why.** Apple lists an individual developer's legal name as the seller. A contributors line is the usual form for an open project with many authors.

**Sources.** [Apple Developer Program enrolment](https://developer.apple.com/programs/enroll/).

### Licences of dependencies

**Decision.** The permissive licences (MIT, Apache-2.0, the BSD licences, ISC, Zlib, and their kin) and MPL-2.0 are allowed everywhere. The GNU licences are allowed only in what does not ship through the app stores: the platform, the service, and the website.

**Why.** The store permission covers only Riffle's own code, so the store builds carry no third-party strong copyleft. MPL-2.0's copyleft is per file and compatible with the stores.

**Sources.** [The FSF's licence list](https://www.gnu.org/licenses/license-list.html).

### Porting tests from XMage

**Decision.** Allowed. XMage is under the MIT licence, so each ported test file keeps XMage's copyright and permission notice.

**Why.** The MIT licence permits copying on the condition that its notice is kept in all copies or substantial portions.

**Sources.** [The MIT licence](https://opensource.org/license/mit).

## Players and their handles

**Decision.** A player's handle, as a source published it with their results, is held in the private `players` dataset, released to the private channel alone for the service ([its datasheet](datasheets/players.md)). Every public table names a player only by a keyed pseudonym. A source's definition says whether its handles may be shown (`show_handle`, false unless set), and it is set true only for a source that publishes names players chose for themselves and whose terms allow showing them; Magic Online's stays false while its results are internal. Hiding is trusted at once and showing needs proof: anyone signed in who claims a handle can hide its results immediately, while linking the results to their profile needs a code they place on the source's profile page, which the service reads once. A person who is not a user asks by email, and staff hide the handle at once, in a step the service logs.

**Why.** A handle is personal data where it points at a person, and Riffle holds it on the ground of legitimate interests, honouring an objection. Anyone could forge a claim, which does no harm when it hides and real harm when it shows. A code on a profile page is the check people know from Mastodon's verified links.

**Sources.** [GDPR article 21](https://gdpr-info.eu/art-21-gdpr/); [Mastodon's profile verification](https://docs.joinmastodon.org/user/profile/#verification).

## Copyright notices, complaints, and moderation

### The copyright agent

**Decision.** Before people's text is shown to others, the owner registers a designated agent with the US Copyright Office, and the content policy then shows the agent's name, postal address, phone, and email. Until then the public-content switch stays off.

**Why.** The safe harbour of 17 U.S.C. 512(c) holds only when the agent's details are posted on the service and filed with the Copyright Office, and the filing must be made by the provider. A designation costs $6 and lasts three years.

**Sources.** [17 U.S.C. 512](https://www.law.cornell.edu/uscode/text/17/512); [the Copyright Office's DMCA directory](https://www.copyright.gov/dmca-directory/faq.html); [37 CFR 201.38](https://www.law.cornell.edu/cfr/text/37/201.38).

### The notice and counter-notice forms

**Decision.** The copyright form asks for what section 512(c)(3) lists: the work, what on Riffle copies it, the claimant's name, postal address, phone, and email, the two statements of good faith and accuracy under penalty of perjury, and a typed full name as a signature. The counter-notice form asks for what section 512(g)(3) lists, including consent to the jurisdiction of a federal court.

**Why.** A notice that lacks these items does not count as notice under the law.

**Sources.** [17 U.S.C. 512](https://www.law.cornell.edu/uscode/text/17/512).

### Telling the author, restoring, and repeat infringers

**Decision.** When text is hidden by a notice, its author is told at once, with the notice's number, the claimant's name, the work named, and the claimant's statement, but never the claimant's address, phone, or email. A valid counter-notice goes to the claimant with the author's name, address, and phone, as the form says before it is sent, and the text returns ten to fourteen business days later unless the claimant has gone to court. An account named in three upheld notices can no longer post text others read.

**Why.** Section 512(g) requires prompt notice to the author, a copy of the counter-notice to the claimant, and restoration in that window, and section 512(i) requires a policy on repeat infringers that users are told about. GitHub passes each notice to the affected user in the same way, and three strikes is the rule most people know from YouTube.

**Sources.** [17 U.S.C. 512](https://www.law.cornell.edu/uscode/text/17/512); [GitHub's DMCA policy](https://docs.github.com/en/site-policy/content-removal-policies/dmca-takedown-policy); [YouTube's copyright strikes](https://support.google.com/youtube/answer/2814000).

### Two addresses for private matters

**Decision.** People who use Riffle write to `support@riffle.gg` about privacy, complaints, accessibility, conduct, and their accounts. Rights holders, authorities, and legal requests go to `legal@riffle.gg`. GitHub issues stay for public bug reports and data corrections.

**Why.** A privacy request or complaint says who someone is, and a public issue tracker would publish it. The EU's Digital Services Act requires a point of contact for users that does not rely solely on automated tools, and one for authorities.

**Sources.** [GDPR article 5](https://gdpr-info.eu/art-5-gdpr/); [Digital Services Act, article 11](https://www.eu-digital-services-act.com/Digital_Services_Act_Article_11.html) and [article 12](https://www.eu-digital-services-act.com/Digital_Services_Act_Article_12.html); [GitLab's privacy requests](https://handbook.gitlab.com/handbook/legal/privacy).

### How long a decision takes

**Decision.** A person decides on every held item within seven days, and the content policy shows how long the oldest one has waited. Seven days is also the answer time for rights holders, security reports, and accessibility barriers.

**Why.** A promise a small project cannot always keep is a risk in itself, and one number for every promise is easier to keep and to remember. The Digital Services Act asks for timely, diligent decisions without fixing a number.

**Sources.** [Digital Services Act, article 16](https://www.eu-digital-services-act.com/Digital_Services_Act_Article_16.html).

### What judges may read

**Decision.** A judge the organiser appoints reads, for that event only, its pairings, standings, results, registrations, and submitted lists, and reads and resolves its judge calls. Judges write nothing else. Each submitted list a judge reads is written to the player's access log.

**Why.** Deck checks and rulings need these: the Magic Tournament Rules and Flesh and Blood's tournament rules both have judges check play against registered lists. Logging each read keeps the promise that people see who reached their data.

**Sources.** [The Magic Tournament Rules, annotated](https://blogs.magicjudges.org/rules/mtr/); [Flesh and Blood's tournament rules](https://rules.fabtcg.com/txt/latest/en-fab-trp.txt).

### The public-content switch, shared lists, and lists with no account

**Decision.** The public-content switch hides content from everyone but its author, who still reads their own lists and custom items and may save a profile as public for when the switch is on. One switch covers every kind of text shown to others. Sharing a list shares its earlier versions too, and the sharing control says so. Submitting a list to an event needs an account; an organiser may enter a list for a player who has none, as part of the organiser's own record. A signed-out reader downloads their work, and Riffle emails nothing to someone without an account.

**Why.** Refusing people their own data is a surprise and works against their right of access. Every major tournament tool ties a list to a player's account for deck checks, and saved data with no account could not be exported or erased. Mail sent to any address anyone types would let strangers use Riffle to send unwanted mail.

**Sources.** [GDPR article 15](https://gdpr-info.eu/art-15-gdpr/).

### Push notifications and moderation tools

**Decision.** A push holds the kind of notification and a one-line summary, never saved data, and the summary names only what the recipient can already see on Riffle. The push contact is `mailto:support@riffle.gg`. No outside company checks what people write: the automatic check runs on Riffle's own servers.

**Why.** A push payload is encrypted end to end, so the browser maker's push service cannot read the summary. RFC 8292 asks for a contact address a push service can reach. Sending people's text to a third party would add a company to the privacy notice for a check the word list already does.

**Sources.** [RFC 8291](https://datatracker.ietf.org/doc/html/rfc8291); [RFC 8292](https://datatracker.ietf.org/doc/html/rfc8292).

## Privacy

### Who is responsible, and what the notice says

**Decision.** The privacy notice names the owner as the person responsible, with `support@riffle.gg` as the contact, and names the EU and UK representative once one is appointed. It gives each purpose with its legal basis and how long its data is kept; the rights of access, correction, erasure, restriction, portability, objection, withdrawing consent, and complaining to a data-protection authority; that the service runs in the United States and its processors are certified under the EU-US Data Privacy Framework; and that Riffle does not sell or share personal information as California's law defines it.

**Why.** Article 13 of the GDPR requires the controller's identity and contact details, the purposes and their bases, the rights, and the right to complain.

**Sources.** [GDPR article 13](https://gdpr-info.eu/art-13-gdpr/).

### Sessions and what an account keeps

**Decision.** A session lasts at most 90 days and ends after 30 days unused; a sign-in link works for 15 minutes; an action that changes sign-in or sharing needs a proof of sign-in made in the last 10 minutes. An ended session is deleted at once, and its sign-in stays in the security record for a year. An outside app's access follows the same limits. A submitted event list is kept with the event until the organiser deletes it, and if its player erases their account the list's contents go and the standings say "a deleted player".

**Why.** These limits are ordinary for a consumer site whose saved data is end-to-end encrypted, and the short proof window guards the actions that matter. The notice publishes them because people are owed how long their data is kept.

**Sources.** [OWASP's session management cheat sheet](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html).

### Outside apps

**Decision.** Revoking an app also ends what it alone made readable. Apps register themselves openly, limited by address, and the consent screen marks an app Riffle has not checked as unverified. Agreeing to a grant needs a recent sign-in. Personal tokens work at `/mcp`.

**Why.** People expect revoking an app to stop its access. The Model Context Protocol's authorization specification expects dynamic client registration, and GitHub's own MCP server accepts personal tokens, which is how command-line tools sign in.

**Sources.** [MCP authorization](https://modelcontextprotocol.io/specification/2025-06-18/basic/authorization); [GitHub's MCP server](https://github.com/github/github-mcp-server).

### Statistics from shared games

**Decision.** A statistic made from games people chose to share is published only when it counts at least ten people and no one of them makes up more than half of it, and the privacy notice says these numbers.

**Why.** A reader is owed the actual thresholds, which each release's manifest records.

### Mail, hosting, and card pictures

**Decision.** The mail provider is Amazon SES. Riffle's hosting is Cloudflare, whose Workers Logs are kept for seven days, as the notice says. Where a page shows a Magic card's picture, it is linked unaltered from Scryfall's image host with no referrer, and the notice names Scryfall as the one other company a picture comes from.

**Why.** Sign-in links are secrets for 15 minutes, and Postmark and Resend keep message bodies for weeks by default while SES keeps none unless archiving is turned on. Scryfall permits linking its images unaltered and forbids proxying them, so linking with no referrer is the most private way to show players pictures.

**Sources.** [Postmark's retention](https://postmarkapp.com/support/article/how-long-are-inbound-and-outbound-messages-stored-in-activity); [Resend's retention](https://resend.com/docs/knowledge-base/how-do-i-ensure-sensitive-data-isnt-stored-on-resend); [SES data protection](https://docs.aws.amazon.com/ses/latest/dg/data-protection.html); [Workers Logs](https://developers.cloudflare.com/workers/observability/logs/workers-logs/); [Scryfall's API terms](https://scryfall.com/docs/api).

### The EU and the UK

**Decision.** Riffle offers accounts everywhere and meets the EU's and the UK's duties first: a representative under article 27 of the GDPR, the UK GDPR, and article 13 of the Digital Services Act; the two points of contact; a statement of reasons with every moderation decision; and the UK's illegal-content risk assessment.

**Why.** The GDPR's exemption from a representative covers only occasional processing, and accounts are Riffle's regular activity. The Digital Services Act requires a legal representative of any provider without an EU establishment, with no exemption for small ones, and the UK's Online Safety Act requires a risk assessment of every user-to-user service. Shutting out EU and UK players would lose many of the people Riffle is for.

**Sources.** [The EDPB on territorial scope](https://gdpr-text.com/en/guidelines/territorialscope/); [Digital Services Act, article 13](https://www.eu-digital-services-act.com/Digital_Services_Act_Article_13.html); [Online Safety Act 2023, section 9](https://www.legislation.gov.uk/ukpga/2023/50/section/9).

### Minimum age

**Decision.** A person must be at least 13, and at least the minimum age their country's law sets.

**Why.** US law defines a child as under 13, and the GDPR lets each member state set an age from 13 to 16. Discord and Archidekt state the rule the same way.

**Sources.** [16 CFR 312.2](https://www.law.cornell.edu/cfr/text/16/312.2); [GDPR article 8](https://gdpr-info.eu/art-8-gdpr/); [Discord's terms](https://discord.com/terms); [Archidekt's terms](https://archidekt.com/terms).

### The companion and the phones

**Decision.** The companion checks for updates when it starts, asks before installing one, and has a setting to stop checking; the check sends only the version and the platform. Saved cards with no account are backed up by each phone's own backup, and the signed-in encrypted database is not.

**Why.** Security fixes reach people only if checking is on by default, and VS Code, Firefox, and Obsidian all offer the same switch. Someone who changes phones expects their saved cards to come with them.

**Sources.** [Tauri's updater](https://v2.tauri.app/plugin/updater/); [Obsidian's updates](https://obsidian.md/help/updates); [Android Auto Backup](https://developer.android.com/identity/data/autobackup).

## Search engines

**Decision.** Public profiles and the public lists page may be indexed, and each account has a setting that asks search engines not to index its profile and public lists. A list shared by link is never indexed. Account, sign-in, and overlay pages send `noindex` as a meta tag and a header rather than being blocked in `robots.txt`, which blocks only `/v1/`.

**Why.** Moxfield, Archidekt, and GitHub let crawlers reach public decks and profiles, and Mastodon's opt-out is the control people know. Google cannot read the `noindex` of a page `robots.txt` blocks, so such a page can still be listed by its address.

**Sources.** [Google: block indexing](https://developers.google.com/search/docs/crawling-indexing/block-indexing); [Mastodon's preferences](https://docs.joinmastodon.org/user/preferences/).

## Accounts and security

**Decision.**

- A passphrase has at least 15 characters and at most 256, with no rules about which characters, and is stretched with Argon2id at 64 MiB, 3 passes, and 4 lanes.
- The passkey input, `riffle.kek.prf.v1`, is one constant in the core that the website and the apps all read, so a passkey made on one unlocks on every other.
- Personal tokens last 30, 90, 180, or 365 days, 30 by default, and never forever.
- Each staff member of a store receives the store's key wrapped to their own keys, and removing one rotates it.
- A release index's signature is verified when the release workflow publishes it, and anyone can verify it from the bundle beside it.
- HTTPS is required for the domain and its subdomains for a year, without joining the browsers' preload list while the domain may still change. A security report is answered within seven days and disclosed 90 days after it or when a fix ships, whichever is first.

**Why.** NIST's current guidance sets 15 characters as the minimum for a password used alone, and this one guards keys that could be attacked offline. The passkey extension gives the same output only for the same input. GitHub's tokens default to 30 days. A key shared by staff cannot be taken back from one who leaves. Sigstore and SLSA place verification where an artifact crosses a trust boundary. The preload list warns that inclusion cannot easily be undone, and 90 days is the common disclosure deadline.

**Sources.** [NIST SP 800-63B-4](https://pages.nist.gov/800-63-4/sp800-63b.html); [OWASP's password storage cheat sheet](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html); [WebAuthn extensions](https://developer.mozilla.org/en-US/docs/Web/API/Web_Authentication_API/WebAuthn_extensions); [GitHub's personal access tokens](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens); [Sigstore: verifying](https://docs.sigstore.dev/cosign/verifying/verify/); [SLSA: verifying artifacts](https://slsa.dev/spec/v1.0/verifying-artifacts); [the HSTS preload list](https://hstspreload.org/); [Project Zero's disclosure policy](https://googleprojectzero.blogspot.com/p/vulnerability-disclosure-policy.html).

## Money and tax

### Donations, payments, and model suggestions

**Decision.** Donations go through GitHub Sponsors, and a supporter may link their account for a supporter mark; paying unlocks nothing. Gifts are not tax-deductible, since Riffle is not a charity. The service holds no money for anyone and takes no payments until a company exists and a payment provider is contracted; a store's own checkout is linked, not hosted. Suggestions from a language model stay off until a provider is named in the consent, which says the provider may not keep or train on what it reads.

**Why.** Wizards' policy allows donations that do not limit the community's access, and GitHub Sponsors handles payment, tax forms, and refunds, so Riffle never holds card details. Holding or moving other people's money brings licensing and card-industry rules a one-person project should not take on. Consent under the GDPR must be specific and informed.

**Sources.** [Wizards' Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy); [GitHub Sponsors](https://docs.github.com/en/sponsors/getting-started-with-github-sponsors/about-github-sponsors); [IRS Publication 526](https://www.irs.gov/publications/p526); [GDPR article 4](https://gdpr-info.eu/art-4-gdpr/).

### Gains and losses

**Decision.**

- Copies leave a lot oldest first unless a sale names the purchase they came from, and the gains view names the method and says other countries count differently.
- A sale is long term when it falls after the same day a year later, so a purchase on 29 February becomes long term on 1 March of the next year. A copy whose holding period is unknown is totalled as unknown.
- Under the gains table: "This is a record of what you entered, worked out as described above. It is not tax advice. Tax rules differ by country, and many treat collectibles differently from shares, so check with your tax authority or a tax professional before you file."

**Why.** First in, first out unless the shares are identified is the US default, and the IRS counts a holding period from the day after purchase. Canada, the UK, and Australia differ mostly in their exemptions for small items, which no method setting captures. US gains on collectibles can be taxed at up to 28 per cent, so a reader who took the table for a tax figure could be wrong either way.

**Sources.** [26 CFR 1.1012-1](https://www.law.cornell.edu/cfr/text/26/1.1012-1); [IRS Publication 550](https://www.irs.gov/publications/p550); [Income Tax Act, section 47](https://laws-lois.justice.gc.ca/eng/acts/I-3.3/section-47.html); [IRS Topic 409](https://www.irs.gov/taxtopics/tc409).

### Amounts and costs

**Decision.** Money is held as exact decimals in millionths and rounded half to even; on screen it is shown with each currency's own decimals, rounded the same way. A purchase price is read from another app's export only where the file states each copy's price and its currency, or the person names the currency; otherwise a copy has no stated cost, never zero. When one day's change mixes a priced purchase with copies that moved with no price, the known price is kept and the change is split, marked as inferred.

**Why.** Millionths are needed for event tickets and in-game currencies below a cent, and half to even is IEEE 754's default rounding. A price read in the wrong currency or per row gives wrong gains, which is worse than an honest unknown.

**Sources.** [Intl.NumberFormat](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/NumberFormat/NumberFormat).

## Game rules and events

### Scoring

**Decision.** Each game's scoring is one record in the core, read by the standings, the Swiss pairing order, and the top-cut odds alike. Magic follows the Magic Tournament Rules: 3 points for a win, 1 for a draw, a bye as a 2–0 win, then opponents' match-win share, game-win share, and opponents' game-win share, each at least 0.33. Flesh and Blood follows Legend Story Studios' tournament rules: 1 point for a win or a bye, none for a draw or a loss, a bye as a round not played, then cumulative match points, match-loss share, opponents' match-loss share, opponents' cumulative match points, and a seeded random draw. Drawn games count one game point of three, and unfinished games are drawn.

**Why.** Scoring Flesh and Blood by Magic's rules gives standings that disagree with every official event. One record for all three readers keeps the standings, the pairings, and the odds from disagreeing with each other.

**Sources.** [MTR appendix C](https://blogs.magicjudges.org/rules/mtr-appendix-c/); [Flesh and Blood's tournament rules, appendix](https://rules.fabtcg.com/en/trp/appendix/).

### Odds and event plans

**Decision.** "Even" odds mean a win is as likely as a loss, with a draw share learned from the game's own results over the last 365 days when they hold at least 1,000 matches, and none otherwise; the page states the share and lets the reader change it. Players still level after every tiebreaker share the cut places evenly in the odds. An event plan has 1 to 20 Swiss rounds and a cut of 2 to 256 players or none, and the plan editor suggests the game's recommended rounds and cut for the number of players.

**Why.** A third each would say a third of matches are drawn, which no real event comes close to, and no draws at all ignores that draws decide cuts. An even share is the expected value of the random draw both games end on. The suggestions come from the publishers' own tables.

**Sources.** [MTR appendix E](https://blogs.magicjudges.org/rules/mtr-appendix-e/); [Flesh and Blood's tournament rules, appendix](https://rules.fabtcg.com/en/trp/appendix/).

## Decks, lists, and the rules engine

**Decision.**

- The sections for cards outside the game are named by each game's rules: Magic has `sideboard` and `companion`, and Flesh and Blood has `inventory`. An empty section is left out of a record.
- Two commanders are allowed when they form a legal pair (partner, partner with, friends forever, or a commander that chooses a Background with a Background). A game has at most four seats.
- A seat's deck may hold up to 500 cards.
- Each pilot's default settings live in the engine, which publishes them.
- A `ratings` draft given no ratings is refused with `draft.ratings_missing`.
- The coverage table's headline counts the keyword rules, the multiplayer rules, and Commander; the other casual variants are reported apart.
- The engine's environment for learners is named `riffle_v0`, its agents `player_0`, `player_1`, and so on.

**Why.** Flesh and Blood's rules call the unchosen cards a player's inventory, and Moxfield and Archidekt show Magic's companion in its own section. Partner pairs are among the most played commanders. Constructed Magic sets no maximum deck size, and real decks run past 250 cards. A draft by a different policy than the one asked for would mislead. Commander is the most played way to play Magic. PettingZoo's own environments name their agents that way.

**Sources.** [Magic's comprehensive rules](https://magic.wizards.com/en/rules); [Flesh and Blood's tournament rules](https://rules.fabtcg.com/txt/latest/en-fab-trp.txt); [PettingZoo's classic environments](https://pettingzoo.farama.org/environments/classic/).

## Search, tiers, and calculators

**Decision.**

- Search results come in order of exact name, then name prefix, then the rest, each by name and never by item id. A name search that finds nothing offers the closest name.
- Archetypes fall into tiers by their win rate's interval: Tier 1 when its lower end is above 52%, Tier 2 above 50%, Tier 3 when it contains 50%, and Tier 4 when its upper end is below 50%. Within a tier they rank by the lower end, and one with fewer than 20 decided matches is listed apart.
- Calculator forms use GET, so an answer is a link that can be shared. Opened from a Flesh and Blood page, the calculators use its numbers: a 60-card deck, 3 copies, a hand of 4, and no mulligan calculator.
- A Phyrexian mana symbol can be paid with 2 life, so it never makes a spell uncastable, and the calculator says so. A cost may be written with leading zeros.

**Why.** Scryfall orders by name and its fuzzy lookup is what players lean on for typos. Players look for named tiers, and drawing them from the interval keeps a small sample with a wide interval out of the top tier; 52% is Vicious Syndicate's published Tier 1 line. A form with no side effects should use GET. Defaults copied from Magic are wrong for Flesh and Blood. Paying Phyrexian mana with life is the rule.

**Sources.** [Scryfall's search syntax](https://scryfall.com/docs/syntax); [Scryfall's fuzzy names](https://scryfall.com/docs/api/cards/named); [a discussion of HSReplay's and Vicious Syndicate's tiers](https://eu.forums.blizzard.com/en/hearthstone/t/tier-lists-hsreplay-vs-vicioussyndicate/1231); [W3C TAG on HTTP GET](https://www.w3.org/2001/tag/doc/whenToUseGet.html); [Magic's comprehensive rules, 107.4f](https://magic.wizards.com/en/rules).

## Collections and imports

**Decision.**

- A line that matches a card but not one printing adds the card, with its printings to choose from, and says so as a warning.
- A Flesh and Blood row whose edition the release lacks falls back to its set and number, then to its name.
- Other apps' exports are read in the layouts their real files have, checked against open-source converters and posted exports, and the guessed Delver Lens layout is dropped: Delver Lens users export with its Moxfield or TCGplayer preset.
- A row with no copies is skipped and counted, in every file; a negative count is an error.
- Cardmarket's conditions map to the American scale as Cardmarket's own table does.
- A lot's id may be any valid UUID; new lots are minted as version 7.

**Why.** Moxfield and Archidekt accept a line that does not settle the printing and let the person fix it later, which beats failing a whole import. A set and number are the strongest facts a row has. People set a count to 0 in a spreadsheet to say they no longer have a card. RFC 9562 advises treating UUIDs as opaque.

**Sources.** [MtgCsvHelper's column map](https://raw.githubusercontent.com/StepKie/MtgCsvHelper/develop/MtgCsvHelper/appsettings.json); [MTGGoldfish's import formats](https://www.mtggoldfish.com/help/import_formats); [ManaBox's import and export guide](https://manabox.app/guides/collection/import-export/); [Cardmarket's card conditions](https://help.cardmarket.com/en/CardCondition); [RFC 9562](https://www.rfc-editor.org/rfc/rfc9562.html).

## Metagame and prices

**Decision.** The metagame's counts cover the last 30, 90, or 365 days back from the day the build was made, or every event, and an archetype that cannot be told is counted as "Unknown" so shares add up to 100%. A price history request takes at most 100 products, and may ask only for the days from a given date. A market release's file for each item holds each printing's prices from its newest day, and the full history stays in the table.

**Why.** Spans that end on the same day can be added across sources, and a source that stopped publishing does not show old events as recent, which is what "the last 30 days" means to a reader. Scryfall's collection endpoint takes 75 identifiers, so 100 is in range, and a `since` date lets a client ask only for what is new.

**Sources.** [Scryfall's collection endpoint](https://scryfall.com/docs/api/cards/collection).

## Recognition

**Decision.** A photograph of a card is recognised by `card-dct256-1`, a perceptual hash the core makes the same way on the iPhone, Android, and the web, for Magic and Flesh and Blood alike.

**Why.** Apple's Vision feature print cannot run on Android or in a browser. One method means one index per game and release, and a card recognised on one device is recognised on all of them.

## The command line

**Decision.** Every command exits 0 when it did its work, 1 when the work failed, 2 when it was asked wrongly, and 3 when it ran and found nothing or a check failed. The jobs' failure notice address is set by `notify_url`, so `notify` names only the command.

**Why.** One exit-code contract lets a script tell wrong from broken. A name that means two things invites mistakes, and the command is the one people type.
