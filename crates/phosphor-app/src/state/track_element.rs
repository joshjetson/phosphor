//! The cells of a track's row the cursor walks, left to right.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackElement {
    Label,
    Fx,
    Volume,
    Mute,
    Solo,
    RecordArm,
    /// Which of the interface's inputs an audio track records. Only on
    /// audio tracks: the cursor steps over it everywhere else.
    Input,
    /// How an instrument track follows the chord track. In the input's
    /// place on an instrument row: the cursor steps over it on audio tracks
    /// and buses, as it steps over the input everywhere but audio.
    Follow,
    /// Where the track sits in the stereo field.
    Pan,
    /// How much of it goes to send bus A, and to B.
    SendA,
    SendB,
    /// `+n`: how many returns past B the track sends to, shown only when
    /// it sends to any. Enter opens the sends block, where they all are.
    MoreSends,
    /// On a return: whether it takes its sends before the tracks' faders
    /// (`pre`) or after (`pst`). Beside its pan, on the routing line.
    PrePost,
    /// On the master: a mono listening check, on its routing line.
    Mono,
    Clip(usize),
}

impl TrackElement {
    pub fn move_right(self, num_clips: usize) -> Self {
        match self {
            Self::Label => Self::Fx,
            Self::Fx => Self::Volume,
            Self::Volume => Self::Mute,
            Self::Mute => Self::Solo,
            Self::Solo => Self::RecordArm,
            // An audio track's input sits beside its arm switch: the two
            // are what a recording is set up with.
            Self::RecordArm => Self::Input,
            // The routing comes after the switches and before the clips: the
            // order the switches are in is muscle memory, and the three new
            // cells are a group of their own on the row below them.
            Self::Input => Self::Follow,
            Self::Follow => Self::Pan,
            Self::Pan => Self::SendA,
            Self::SendA => Self::SendB,
            Self::SendB => Self::MoreSends,
            Self::MoreSends => Self::PrePost,
            Self::PrePost => Self::Mono,
            Self::Mono => {
                if num_clips > 0 { Self::Clip(0) } else { Self::Mono }
            }
            Self::Clip(i) => {
                if i + 1 < num_clips { Self::Clip(i + 1) } else { Self::Clip(i) }
            }
        }
    }

    pub fn move_left(self) -> Self {
        match self {
            Self::Label => Self::Label,
            Self::Fx => Self::Label,
            Self::Volume => Self::Fx,
            Self::Mute => Self::Volume,
            Self::Solo => Self::Mute,
            Self::RecordArm => Self::Solo,
            Self::Input => Self::RecordArm,
            Self::Follow => Self::Input,
            Self::Pan => Self::Follow,
            Self::SendA => Self::Pan,
            Self::SendB => Self::SendA,
            Self::PrePost => Self::MoreSends,
            Self::MoreSends => Self::SendB,
            Self::Mono => Self::PrePost,
            Self::Clip(0) => Self::Mono,
            Self::Clip(i) => Self::Clip(i - 1),
        }
    }
}
