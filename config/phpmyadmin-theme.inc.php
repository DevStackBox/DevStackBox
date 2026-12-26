<?php
// Preserved upgrade configs can still contain the former public default.
// Discard only that value. Keep custom keys intact.
if (is_string($cfg['blowfish_secret'] ?? null)
    && hash('sha256', $cfg['blowfish_secret']) === 'dba9742fc777ba6c66ba043e5e45a524845aee96e2381a002d71f5744156b8b6') {
    $cfg['blowfish_secret'] = '';
}

// Only persist keys in the managed user profile, never under the web root.
// Leave phpMyAdmin's per-session fallback in place for custom paths or I/O errors.
if (($cfg['blowfish_secret'] ?? '') === '') {
    $cfg['blowfish_secret'] = (static function (string $tmp): string {
        $tmp = str_replace('\\', '/', $tmp);
        if (!preg_match('~^[a-z]:/.+/devstackbox/tmp/?$~iD', $tmp) || !is_dir($tmp)) {
            return '';
        }
        $dir = dirname($tmp) . '/phpmyadmin';
        if (!is_dir($dir) || is_link($dir)) {
            return '';
        }
        $file = $dir . '/cookie.key';
        if (is_link($file)) {
            return '';
        }
        $stream = @fopen($file, 'c+b');
        if (!$stream) {
            return '';
        }
        try {
            if (!flock($stream, LOCK_EX)) {
                return '';
            }
            $key = fread($stream, 33);
            if ($key === '') {
                $key = random_bytes(32);
                if (fwrite($stream, $key) !== 32 || !fflush($stream)) {
                    return '';
                }
            }
            return is_string($key) && strlen($key) === 32 ? $key : '';
        } finally {
            fclose($stream);
        }
    })((string) ini_get('sys_temp_dir'));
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
