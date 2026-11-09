# Test image for the PHP-FPM integration tests (src/hosting/php/docker_tests.rs):
#   docker build --build-arg V=8.2 -t mt-dbphp-php:8.2 tests/docker/php
#   docker build --build-arg V=8.3 -t mt-dbphp-php:8.3 tests/docker/php
ARG V=8.3
FROM php:${V}-fpm
RUN apt-get update \
 && apt-get install -y --no-install-recommends libfcgi-bin \
 && rm -rf /var/lib/apt/lists/* \
 && docker-php-ext-install opcache \
 && mkdir -p /run/php /etc/metrial-pools \
 && echo 'include=/etc/metrial-pools/*.conf' >> /usr/local/etc/php-fpm.conf
