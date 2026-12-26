<?php
// Preserved upgrade configs can still contain the former public default.
// Use phpMyAdmin's session key for that value only. Keep custom keys intact.
if (is_string($cfg['blowfish_secret'] ?? null)
    && hash('sha256', $cfg['blowfish_secret']) === 'dba9742fc777ba6c66ba043e5e45a524845aee96e2381a002d71f5744156b8b6') {
    $cfg['blowfish_secret'] = '';
}

// DevStackBox's packaged phpMyAdmin has one supported theme.
$cfg['ThemeDefault'] = 'pmahomme';
$cfg['ThemeManager'] = false;
$cfg['ThemePerServer'] = false;
// Old HTTP/HTTPS theme cookies otherwise trigger a missing-theme error in 5.2.x.
// Ignore only theme cookies for this request; leave authentication cookies intact.
foreach (array_keys($_COOKIE) as $themeCookie) {
    if (preg_match('/^(?:__Secure-)?pma_theme(?:-[0-9]+)?(?:_https)?$/D', $themeCookie)) {
        unset($_COOKIE[$themeCookie]);
    }
}
unset($themeCookie);
