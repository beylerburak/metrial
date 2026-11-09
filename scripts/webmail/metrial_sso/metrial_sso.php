<?php
/**
 * metrial: one-click webmail from the panel (docs/mail.md › Webmail › Single sign-on).
 * Installed and kept up to date by scripts/webmail-setup.sh; do not edit on the server.
 *
 * `/?_metrial_sso=<token>`: the token is redeemed once at the panel (loopback, with the secret only
 * this pool can read) for the mailbox address, bound to this host and the visitor's address. The
 * session then belongs to that mailbox (its own Roundcube user and identity); IMAP and SMTP log in
 * through Dovecot's master user (`<address>*metrial-webmail`, accepted from loopback only), whose
 * password stays in a root:metrial-webmail file and never enters the session. Logout ends it like
 * any other session. A master login name typed into the login form is refused.
 */
class metrial_sso extends rcube_plugin
{
    const PARAM = '_metrial_sso';
    const MASTER = 'metrial-webmail';
    const SEPARATOR = '*';

    public function init()
    {
        $this->add_hook('startup', [$this, 'startup']);
        $this->add_hook('authenticate', [$this, 'authenticate']);
        $this->add_hook('storage_connect', [$this, 'storage_connect']);
        $this->add_hook('smtp_connect', [$this, 'smtp_connect']);
        $this->add_hook('login_failed', [$this, 'login_failed']);
    }

    /** A link opens the login action straight away. */
    public function startup($args)
    {
        if (isset($_GET[self::PARAM])) {
            $args['task'] = 'login';
            $args['action'] = 'login';
        }
        return $args;
    }

    public function authenticate($args)
    {
        $token = isset($_GET[self::PARAM]) && is_string($_GET[self::PARAM]) ? $_GET[self::PARAM] : null;
        if ($token === null) {
            // The form: never a master login, never a leftover single sign-on flag.
            unset($_SESSION['metrial_sso']);
            if (strpos((string) $args['user'], self::SEPARATOR) !== false) {
                $args['abort'] = true;
            }
            return $args;
        }
        $address = preg_match('/^[0-9a-f]{64}$/', $token) ? $this->redeem($token) : null;
        if ($address === null) {
            $this->add_texts('localization/');
            $args['abort'] = true;
            $args['valid'] = false;
            $args['error'] = $this->gettext('expired');
            return $args;
        }
        $rcmail = rcmail::get_instance();
        if (!empty($_SESSION['user_id'])) {
            // Another mailbox was open in this browser: that session ends first.
            $rcmail->kill_session();
        }
        $_SESSION['metrial_sso'] = true;
        $args['user'] = $address;
        // Never used for a login (storage_connect/smtp_connect put the master login in); Roundcube
        // keeps it (encrypted) as the session's password.
        $args['pass'] = 'metrial-sso';
        $args['cookiecheck'] = false;
        $args['valid'] = true;
        return $args;
    }

    public function login_failed($args)
    {
        unset($_SESSION['metrial_sso']);
        return $args;
    }

    public function storage_connect($args)
    {
        if (!empty($_SESSION['metrial_sso']) && ($master = $this->master_password()) !== null) {
            $args['user'] = $this->plain_user($args['user']) . self::SEPARATOR . self::MASTER;
            $args['pass'] = $master;
        }
        return $args;
    }

    public function smtp_connect($args)
    {
        if (!empty($_SESSION['metrial_sso']) && ($master = $this->master_password()) !== null) {
            $user = rcmail::get_instance()->get_user_name();
            $args['smtp_user'] = $this->plain_user((string) $user) . self::SEPARATOR . self::MASTER;
            $args['smtp_pass'] = $master;
        }
        return $args;
    }

    /** The address without a master suffix (never doubled). */
    private function plain_user($user)
    {
        $pos = strpos($user, self::SEPARATOR);
        return $pos === false ? $user : substr($user, 0, $pos);
    }

    private function master_password()
    {
        $file = rcmail::get_instance()->config->get('metrial_sso_master_file');
        if (!$file || !is_readable($file)) {
            return null;
        }
        $secret = trim((string) file_get_contents($file));
        return strlen($secret) >= 32 ? $secret : null;
    }

    /** The mailbox address for a token, or null (every refusal looks the same). */
    private function redeem($token)
    {
        $config = rcmail::get_instance()->config;
        $url = $config->get('metrial_sso_redeem_url');
        $secret_file = $config->get('metrial_sso_secret_file');
        if (!$url || !$secret_file || !is_readable($secret_file)) {
            return null;
        }
        $secret = trim((string) file_get_contents($secret_file));
        if ($secret === '') {
            return null;
        }
        $host = isset($_SERVER['HTTP_HOST']) ? (string) $_SERVER['HTTP_HOST'] : '';
        $ip = isset($_SERVER['REMOTE_ADDR']) ? (string) $_SERVER['REMOTE_ADDR'] : '';
        $context = stream_context_create(['http' => [
            'method' => 'POST',
            'header' => "Content-Type: application/json\r\nX-Metrial-Webmail-Secret: $secret\r\n",
            'content' => json_encode(['token' => $token, 'host' => $host, 'ip' => $ip]),
            'timeout' => 5,
            'follow_location' => 0,
            'ignore_errors' => true,
            'proxy' => '',
        ]]);
        $body = @file_get_contents($url, false, $context);
        $status = isset($http_response_header[0]) && preg_match('~ (\d{3})~', $http_response_header[0], $m) ? (int) $m[1] : 0;
        if ($body === false || $status !== 200) {
            return null;
        }
        $data = json_decode($body, true);
        $address = is_array($data) && isset($data['address']) && is_string($data['address']) ? $data['address'] : '';
        // Same shape the panel allows for an address; nothing that could change the login name.
        return preg_match('/^[a-z0-9._+-]+@[a-z0-9.-]+$/', $address) ? $address : null;
    }
}
