# Embedded at compile time. Only the macOS permission button starts this
# transient process. Its only input is an 11-byte UTC timestamp or zero.
use strict;
use warnings;
use Socket qw(AF_UNIX SOCK_STREAM sockaddr_un);
use POSIX qw(strftime);
use Time::Local qw(timelocal_modern);
%ENV = (PATH => '/usr/bin:/bin:/usr/sbin:/sbin');
$SIG{PIPE} = 'IGNORE';
my ($id) = $ARGV[0] =~ /\A([a-f0-9]{32})\z/ or die;
my $owner = "app.hobbychive.watcher.$id";
socket(my $channel, AF_UNIX, SOCK_STREAM, 0) or die;
connect($channel, sockaddr_un("/private/tmp/watcher-$id/wake")) or die;
my $armed = 0;
sub stamp {
    my @date = localtime($_[0]);
    return strftime('%m/%d/%y %H:%M:%S', @date);
}
sub clear_alarm {
    return 1 unless $armed;
    if ($armed > time && system('/usr/bin/pmset','schedule','cancel','wake',stamp($armed),$owner) != 0) {
        return 0;
    }
    $armed = 0;
    return 1;
}
sub update {
    my ($when) = @_;
    return 1 if $when == $armed;
    return 0 unless clear_alarm();
    return 1 unless $when;
    my $now = time;
    return 0 if $when <= $now || $when > $now+604860;
    # pmset uses local civil time. Reject ambiguous fall-back conversions.
    my @d = localtime($when);
    return 0 if timelocal_modern(@d[0..4], $d[5]+1900) != $when;
    return 0 if system('/usr/bin/pmset','schedule','wake',stamp($when),$owner) != 0;
    $armed = $when;
    return 1;
}
END { clear_alarm() }
while (1) {
    my $frame = '';
    while (length($frame)<11) {
        my $n = sysread($channel, $frame, 11-length($frame), length($frame));
        exit 0 unless $n;
    }
    my ($at) = $frame =~ /\A([0-9]{10})\n\z/ or last;
    my $ok = update(0+$at);
    last unless syswrite($channel, $ok ? '1' : '0', 1);
}
