import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { addWeeks, formatWeek, weekLabel, weekStart } from '../src/lib/week.ts';

function row(page: Page, title: string): Locator {
	return page.getByRole('listitem').filter({ has: page.getByRole('link', { name: title, exact: true }) });
}

function dotColor(mark: Locator): Promise<string> {
	return mark.evaluate((el) => getComputedStyle(el, '::before').backgroundColor);
}

test('an open tab switches to a newly deployed client on its next navigation', async ({ page }) => {
	const versionFile = resolve(import.meta.dirname, '../build/_app/version.json');
	const deployed = readFileSync(versionFile, 'utf8');
	await page.clock.install();
	await page.goto('/');
	// A full page load discards this marker; switching pages inside the app keeps it.
	await page.evaluate(() => Object.assign(window, { marker: true }));
	const marker = () => page.evaluate(() => 'marker' in window);
	const poll = async () => {
		const checked = page.waitForResponse((response) => response.url().endsWith('/_app/version.json'));
		await page.clock.fastForward('01:01');
		await checked;
	};

	// An article no other test generates for, since the server state is shared.
	await poll();
	await page.getByRole('link', { name: 'Blog only story' }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Blog only story' })).toBeVisible();
	expect(await marker(), 'same version: the page is switched inside the app').toBe(true);

	try {
		// What a deployment changes for an open tab.
		writeFileSync(versionFile, JSON.stringify({ version: 'deployed-later' }));
		await poll();
		await page.getByRole('link', { name: 'anten4' }).click();
		await expect(page.getByRole('link', { name: 'Blog only story' })).toBeVisible();
		expect(await marker(), 'new version: the next page is loaded from the server').toBe(false);
	} finally {
		writeFileSync(versionFile, deployed);
	}
});

test('pages the list by week', async ({ page }) => {
	const thisWeek = weekStart(new Date());
	const lastWeek = addWeeks(thisWeek, -1);
	const heading = page.getByRole('heading', { level: 1 });

	// Everything was collected just now, so this week is both the oldest and the newest.
	await page.goto('/');
	await expect(heading).toHaveText(weekLabel(thisWeek));
	await expect(page.getByRole('link', { name: 'Lighthouse automation' })).toBeVisible();
	await expect(page.getByRole('link', { name: 'Previous week' })).toHaveAttribute('aria-disabled', 'true');
	await expect(page.getByRole('link', { name: 'Next week' })).toHaveAttribute('aria-disabled', 'true');
	await expect(page.getByRole('link', { name: 'This week' })).toHaveCount(0);

	await page.goto(`/?week=${formatWeek(lastWeek)}`);
	await expect(heading).toHaveText(weekLabel(lastWeek));
	await expect(page.getByText('No articles in this week.')).toBeVisible();
	await expect(page.getByRole('link', { name: 'This week' })).toBeVisible();
	await page.getByRole('link', { name: 'Next week' }).click();
	await expect(page).toHaveURL(`/?week=${formatWeek(thisWeek)}`);
	await expect(page.getByRole('link', { name: 'Lighthouse automation' })).toBeVisible();

	await page.goto('/?week=not-a-date');
	await expect(page.getByText('"not-a-date" is not a date; use YYYY-MM-DD')).toBeVisible();
});

test('shows tokens and plan utilization, updated as Claude Code runs', async ({ page }) => {
	await page.goto('/');
	const summary = page.getByRole('link', { name: 'Usage' });
	// The header shows e.g. "950 tokens" or "1.2K tokens".
	const tokens = async () => {
		const [, value, unit] = (await summary.innerText()).match(/^([\d.]+)([KMB]?) tokens/) ?? [];
		return Number(value) * ({ '': 1, K: 1e3, M: 1e6, B: 1e9 } as Record<string, number>)[unit ?? ''];
	};
	await expect(summary).toContainText('tokens');
	const before = await tokens();

	// An article no other test generates for: its translation, summary and polishing are new runs.
	await page.getByRole('link', { name: 'HN story' }).click();
	await expect(page.getByRole('tabpanel')).toContainText('Engineers studied the problem for weeks');
	await page.getByRole('tab', { name: 'Japanese' }).click();
	await expect(page.getByRole('tabpanel')).toContainText('fake translation (polished)');
	// The fake claude reports 25% of a seven-day window; no reload happens.
	await expect(summary).toContainText('7d 25%');
	await expect.poll(tokens).toBeGreaterThan(before);
	// The article page counts this article's runs.
	await page.getByRole('tab', { name: 'Summary' }).click();
	await expect(page.getByRole('tabpanel')).toContainText('fake summary (polished)');
	const articleUsage = page.getByLabel('Tokens used for this article');
	for (const kind of ['tokens', 'Translation drafts', 'Summary drafts', 'Polishing (yomiyasu)']) {
		await expect(articleUsage).toContainText(kind);
	}
	await expect(articleUsage).not.toContainText('Chat');

	await summary.click();
	await expect(page.getByRole('heading', { level: 1, name: 'Usage' })).toBeVisible();
	await expect(page.getByRole('meter', { name: '7d utilization' })).toHaveAttribute('aria-valuenow', '25');
	const byUse = page.getByRole('table', { name: 'By use' });
	for (const kind of ['Translation drafts', 'Summary drafts', 'Polishing (yomiyasu)']) {
		await expect(byUse.getByRole('rowheader', { name: kind })).toBeVisible();
	}
	await expect(page.getByRole('table', { name: 'By model' }).getByRole('rowheader', { name: 'haiku' })).toBeVisible();
});

test('marks Hacker News job posts as ads', async ({ page }) => {
	await page.goto('/');
	await expect(row(page, 'Acme is looking for engineers').locator('.ad')).toHaveText('Ad');
	await expect(row(page, 'HN story').locator('.ad')).toHaveCount(0);
	await expect(row(page, 'Lighthouse automation').locator('.ad')).toHaveCount(0);

	await page.getByRole('link', { name: 'Acme is looking for engineers' }).click();
	await expect(page.getByRole('article').locator('header .ad')).toHaveText('Ad');
});

test('marks each article with the feeds it was found in, in their colors', async ({ page }) => {
	await page.goto('/');
	const clocks = row(page, 'Chat about clocks').locator('.source');
	await expect(clocks).toHaveText(['Mock News', 'Mock Blog']);
	await expect(row(page, 'Lighthouse automation').locator('.source')).toHaveText(['Mock News']);
	await expect(row(page, 'Blog only story').locator('.source')).toHaveText(['Mock Blog']);
	expect(await dotColor(clocks.nth(0))).toBe('rgb(255, 102, 0)');
	expect(await dotColor(clocks.nth(1))).toBe('rgb(51, 102, 204)');
	// The domain of the article itself is shown next to the marks.
	await expect(row(page, 'Chat about clocks')).toContainText('127.0.0.1');
});

test('lists collected articles and reads one as original, translation and summary', async ({ page }) => {
	await page.goto('/');
	await expect(page.getByRole('link', { name: 'Chat about clocks' })).toBeVisible();
	await page.getByRole('link', { name: 'Lighthouse automation' }).click();

	await expect(page).toHaveURL(/\/articles\/\d+$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Lighthouse automation' })).toBeVisible();
	const panel = page.getByRole('tabpanel');
	await expect(panel.getByText('Engineers studied the problem for weeks').first()).toBeVisible();

	// Opening the article starts both generations; the translation draft streams in while it is written,
	await page.getByRole('tab', { name: 'Japanese' }).click();
	await expect(async () => {
		const text = await panel.innerText();
		expect(text).toContain('Generating...');
		expect(text).toContain('fake');
	}).toPass({ intervals: [50] });
	// stays on screen while yomiyasu polishes it,
	await expect(async () => {
		const text = await panel.innerText();
		expect(text).toContain('Polishing with yomiyasu...');
		expect(text).toContain('fake translation');
		expect(text).not.toContain('(polished)');
	}).toPass({ intervals: [50] });
	// and is replaced by the polished text.
	await expect(panel).toContainText('fake translation (polished)');
	await expect(panel).not.toContainText('Polishing with yomiyasu');

	await page.getByRole('tab', { name: 'Summary' }).click();
	await expect(panel).toContainText('fake summary (polished)');

	// Saved results are shown again after a reload.
	await page.reload();
	await page.getByRole('tab', { name: 'Japanese' }).click();
	await expect(page.getByRole('tabpanel')).toContainText('fake translation (polished)');
});

test('chats with Claude in one session per article', async ({ page }) => {
	await page.goto('/');
	await page.getByRole('link', { name: 'Chat about clocks' }).click();
	await page.getByRole('button', { name: 'Chat' }).click();
	const dialog = page.getByRole('dialog');
	await expect(dialog.getByText(/&& claude$/)).toBeVisible();

	// Plain Enter must not send: it also confirms Japanese IME conversion.
	const box = dialog.getByRole('textbox', { name: 'Message' });
	await box.fill('first question');
	await box.press('Enter');
	await expect(box).toHaveValue('first question\n');
	await expect(dialog.getByText('Ask Claude anything about this article.')).toBeVisible();

	await box.press('Control+Enter');
	await expect(dialog.getByText('new reply to: first question')).toBeVisible();
	await expect(box).toHaveValue('');
	await expect(dialog.getByText(/&& claude --resume [0-9a-f-]{36}$/)).toBeVisible();

	await box.fill('TOOL SLOW second question');
	await dialog.getByRole('button', { name: 'Send' }).click();
	await expect(dialog.getByText('Bash: echo hi')).toBeVisible();
	await expect(dialog.getByText('resumed reply to: TOOL SLOW second question')).toBeVisible();

	await page.reload();
	await page.getByRole('button', { name: 'Chat' }).click();
	await expect(page.getByRole('dialog').getByText('first question', { exact: true })).toBeVisible();
	await expect(page.getByRole('dialog').getByText('resumed reply to: TOOL SLOW second question')).toBeVisible();
});

test('adds an article by URL', async ({ page }) => {
	await page.goto('/');
	await page.getByRole('button', { name: 'Add link' }).click();
	const url = page.getByRole('textbox', { name: 'URL' });

	// The browser rejects text that is not a URL before anything is sent...
	await url.fill('not a url');
	await page.getByRole('button', { name: 'Add', exact: true }).click();
	expect(await url.evaluate((input: HTMLInputElement) => input.validity.valid)).toBe(false);
	// ...and the server's reason is shown for URLs it cannot add.
	await url.fill('ftp://example.com/file');
	await page.getByRole('button', { name: 'Add', exact: true }).click();
	await expect(page.getByRole('dialog').getByRole('alert')).toContainText('unsupported URL scheme');

	await url.fill('http://127.0.0.1:18081/articles/added');
	await page.getByRole('button', { name: 'Add', exact: true }).click();
	await expect(page).toHaveURL(/\/articles\/\d+$/);
	await expect(page.getByRole('heading', { level: 1 })).toContainText('added');
	await expect(page.getByRole('tabpanel').getByText('Engineers studied the problem for weeks').first()).toBeVisible();

	await page.goto('/');
	const added = page.getByRole('listitem').first();
	await expect(added).toContainText('added');
	const manual = added.locator('.source');
	await expect(manual).toHaveText(['Manual']);
	// The manual source has no color of its own and is drawn in the muted text color.
	const muted = await added.locator('.meta').evaluate((el) => getComputedStyle(el).color);
	expect(await dotColor(manual)).toBe(muted);
});
