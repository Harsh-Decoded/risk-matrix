/** Where signing in leads: an address inside this app from `?redirect=`, never one of another site. */
export const safeRedirect = (to: string | undefined): string => (to && /^\/(?![/\\])/.test(to) && !to.startsWith('/login') ? to : '/')
