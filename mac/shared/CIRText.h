#import <Foundation/Foundation.h>

// The user interface is in English and Turkish.
BOOL CIRTurkish(void);
static inline NSString *_Nonnull CIRText(NSString *_Nonnull english, NSString *_Nonnull turkish) { return CIRTurkish() ? turkish : english; }
