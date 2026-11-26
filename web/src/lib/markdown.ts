import DOMPurify from 'dompurify';
import { marked } from 'marked';

DOMPurify.addHook('afterSanitizeAttributes', (node) => {
	if (node.tagName === 'A' && node.hasAttribute('href')) {
		node.setAttribute('target', '_blank');
		node.setAttribute('rel', 'noopener noreferrer');
	}
	if (node.tagName === 'IMG') node.setAttribute('loading', 'lazy');
});

// The Markdown comes from third-party pages: besides scripts, keep it from restyling the app.
const config = { FORBID_TAGS: ['style', 'form'], FORBID_ATTR: ['style'] };

export function renderMarkdown(source: string): string {
	return DOMPurify.sanitize(marked.parse(source, { async: false }), config);
}
