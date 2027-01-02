// All state and FSEvents callbacks run on the main queue.
#import <AppKit/AppKit.h>
#import <CoreServices/CoreServices.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>
#include <stdatomic.h>

extern void airhand_finder_pasted(uint64_t generation, const char *directory);
static FSEventStreamRef stream;
static NSURL *source;
static NSString *marker;
static NSData *secret;
static uint64_t currentGeneration;
static struct stat original;
static _Atomic NSInteger ownedChange = -1;

bool airhand_finder_owns(void) {
    NSInteger change = atomic_load(&ownedChange);
    return change >= 0 && NSPasteboard.generalPasteboard.changeCount == change;
}

void airhand_finder_clear(void) {
    if (stream) {
        FSEventStreamStop(stream);
        FSEventStreamInvalidate(stream);
        FSEventStreamRelease(stream);
        stream = NULL;
    }
    if (airhand_finder_owns()) [NSPasteboard.generalPasteboard clearContents];
    atomic_store(&ownedChange, -1);
    if (source) unlink(source.fileSystemRepresentation);
    source = nil;
    marker = nil;
    secret = nil;
}

static void observed(ConstFSEventStreamRef sender, void *ctx, size_t count, void *paths,
                     const FSEventStreamEventFlags flags[], const FSEventStreamEventId ids[]) {
    (void)ctx;
    (void)count;
    (void)flags;
    (void)ids;
    if (sender != stream || !airhand_finder_owns()) return;
    NSArray<NSString *> *names = (__bridge NSArray *)paths;
    for (NSString *path in names) {
        if (![path.lastPathComponent isEqualToString:marker]) continue;
        const char *p = path.fileSystemRepresentation;
        int fd = open(p, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
        if (fd < 0) continue;
        struct stat info;
        char bytes[36];
        bool copied = fstat(fd, &info) == 0 && S_ISREG(info.st_mode) &&
            info.st_uid == geteuid() && info.st_size == sizeof(bytes) &&
            (info.st_dev != original.st_dev || info.st_ino != original.st_ino) &&
            read(fd, bytes, sizeof(bytes)) == sizeof(bytes) &&
            memcmp(bytes, secret.bytes, sizeof(bytes)) == 0;
        close(fd);
        if (copied && unlink(p) == 0)
            airhand_finder_pasted(currentGeneration, path.stringByDeletingLastPathComponent.fileSystemRepresentation);
    }
}

bool airhand_finder_publish(uint64_t generation) {
    airhand_finder_clear();
    currentGeneration = generation;
    marker = [@".airhand-paste-" stringByAppendingString:NSUUID.UUID.UUIDString];
    secret = [NSUUID.UUID.UUIDString dataUsingEncoding:NSASCIIStringEncoding];
    source = [[NSURL fileURLWithPath:NSTemporaryDirectory() isDirectory:YES]
              URLByAppendingPathComponent:marker];
    if (![secret writeToURL:source options:NSDataWritingWithoutOverwriting error:nil] ||
        lstat(source.fileSystemRepresentation, &original) != 0) goto failed;
    stream = FSEventStreamCreate(NULL, observed, NULL, (__bridge CFArrayRef)@[@"/"],
        kFSEventStreamEventIdSinceNow, 0.05, kFSEventStreamCreateFlagFileEvents |
        kFSEventStreamCreateFlagUseCFTypes | kFSEventStreamCreateFlagNoDefer);
    if (!stream) goto failed;
    FSEventStreamSetDispatchQueue(stream, dispatch_get_main_queue());
    if (!FSEventStreamStart(stream)) goto failed;
    [NSPasteboard.generalPasteboard clearContents];
    if (![NSPasteboard.generalPasteboard writeObjects:@[source]]) goto failed;
    atomic_store(&ownedChange, NSPasteboard.generalPasteboard.changeCount);
    return true;
failed:
    airhand_finder_clear();
    return false;
}
