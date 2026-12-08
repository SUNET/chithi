#include "bindings/bindings.h"
#import <objc/runtime.h>
#import <UIKit/UIKit.h>

extern "C" bool chithi_present_attachment(void *controller, const char *path, bool exportFile) {
	UIViewController *presenter = (__bridge UIViewController *)controller;
	while (presenter.presentedViewController) {
		presenter = presenter.presentedViewController;
	}
	if (!presenter.view.window || presenter.isBeingDismissed) return false;

	NSURL *fileURL = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
	if (exportFile) {
		UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
			initForExportingURLs:@[fileURL] asCopy:YES];
		[presenter presentViewController:picker animated:YES completion:nil];
		return true;
	}

	UIDocumentInteractionController *document =
		[UIDocumentInteractionController interactionControllerWithURL:fileURL];
	CGRect anchor = CGRectMake(
		CGRectGetMidX(presenter.view.bounds), CGRectGetMidY(presenter.view.bounds), 1, 1);
	if (![document presentOpenInMenuFromRect:anchor inView:presenter.view animated:YES]) {
		return false;
	}
	// UIKit needs the controller to remain alive until the user picks an app.
	static char attachmentControllerKey;
	objc_setAssociatedObject(presenter, &attachmentControllerKey, document, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
	return true;
}

int main(int argc, char * argv[]) {
	ffi::start_app();
	return 0;
}
