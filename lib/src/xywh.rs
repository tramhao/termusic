use crate::config::v2::tui::{Alignment, CoverArt};
use anyhow::{Result, bail};
use image::DynamicImage;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignmentWrap(Alignment);

impl AlignmentWrap {
    const fn x(&self, absolute_x: u32, width: u32) -> u32 {
        match self.0 {
            Alignment::BottomRight | Alignment::TopRight => {
                Self::get_size_substract(absolute_x, width)
            }
            Alignment::BottomLeft | Alignment::TopLeft => absolute_x,
        }
    }
    const fn y(&self, absolute_y: u32, height: u32) -> u32 {
        match self.0 {
            Alignment::BottomRight | Alignment::BottomLeft => {
                Self::get_size_substract(absolute_y, height / 2)
            }
            Alignment::TopRight | Alignment::TopLeft => absolute_y,
        }
    }

    const fn get_size_substract(absolute_size: u32, size: u32) -> u32 {
        if absolute_size > size {
            return absolute_size - size;
        }
        0
    }
}

#[derive(Clone, Debug)]
pub struct Xywh {
    pub x_between_1_100: u32,
    pub y_between_1_100: u32,
    pub width_between_1_100: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub align: AlignmentWrap,
}

impl From<&CoverArt> for Xywh {
    fn from(value: &CoverArt) -> Self {
        // TODO: actually apply scale
        Self {
            align: AlignmentWrap(value.align),
            ..Default::default()
        }
    }
}

impl Default for Xywh {
    #[allow(clippy::cast_lossless, clippy::cast_possible_truncation)]
    fn default() -> Self {
        let width = 20_u32;
        let height = 20_u32;
        let (term_width, term_height) = Self::get_terminal_size_u32();
        let x = term_width.saturating_sub(1);
        let y = term_height.saturating_sub(9);

        Self {
            x_between_1_100: 100,
            y_between_1_100: 77,
            width_between_1_100: width,
            x,
            y,
            width,
            height,
            align: AlignmentWrap(Alignment::default()),
        }
    }
}
impl Xywh {
    pub fn move_left(&mut self) {
        self.x_between_1_100 = self.x_between_1_100.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        self.x_between_1_100 += 1;
        self.x_between_1_100 = self.x_between_1_100.min(100);
    }

    pub fn move_up(&mut self) {
        self.y_between_1_100 = self.y_between_1_100.saturating_sub(2);
    }

    pub fn move_down(&mut self) {
        self.y_between_1_100 += 2;
        self.y_between_1_100 = self.y_between_1_100.min(100);
    }
    pub fn zoom_in(&mut self) {
        self.width_between_1_100 += 1;
        self.width_between_1_100 = self.width_between_1_100.min(100);
    }

    pub fn zoom_out(&mut self) {
        self.width_between_1_100 = self.width_between_1_100.saturating_sub(1);
    }

    pub fn update_size(&self, image: &DynamicImage) -> Result<Self> {
        self.update_size_with_cell_aspect_ratio(image, None)
    }

    /// Calculate the drawing position using the pixel width / height of a terminal cell.
    pub fn update_size_with_cell_aspect_ratio(
        &self,
        image: &DynamicImage,
        cell_aspect_ratio: Option<f64>,
    ) -> Result<Self> {
        let (term_width, term_height) = Self::get_terminal_size_u32();
        let (x, y, width, height) =
            self.calculate_xywh(term_width, term_height, image, cell_aspect_ratio)?;
        Ok(Self {
            x_between_1_100: self.x_between_1_100,
            y_between_1_100: self.y_between_1_100,
            width_between_1_100: self.width_between_1_100,
            x,
            y,
            width,
            height,
            align: self.align.clone(),
        })
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn calculate_xywh(
        &self,
        term_width: u32,
        term_height: u32,
        image: &DynamicImage,
        cell_aspect_ratio: Option<f64>,
    ) -> Result<(u32, u32, u32, u32)> {
        let requested_width = self.get_width(term_width)?;
        let row_budget = self.width_between_1_100 * term_height / 100;
        let scaled_image_height = f64::from(image.height()) * cell_aspect_ratio.unwrap_or(0.5);
        let image_width = f64::from(image.width());
        let width_for_rows = (f64::from(row_budget) * image_width / scaled_image_height) as u32;
        let mut width = requested_width.min(width_for_rows);
        if cell_aspect_ratio.is_some() {
            // Match viuer's column limit for small images when using Kitty.
            width = width.min(image.width());
        }
        let rows = (f64::from(width) * scaled_image_height / image_width).ceil() as u32;
        let height = rows.saturating_mul(2);
        let (absolute_x, absolute_y) = (
            self.x_between_1_100 * term_width / 100,
            self.y_between_1_100 * term_height / 100,
        );
        let (x, y) = (
            self.align.x(absolute_x, width),
            self.align.y(absolute_y, height),
        );
        Ok((x, y, width, height))
    }

    fn get_width(&self, term_width: u32) -> Result<u32> {
        let width = self.width_between_1_100 * term_width / 100;
        Self::safe_guard_width_or_height(width, term_width)
    }

    fn safe_guard_width_or_height(size: u32, size_max: u32) -> Result<u32> {
        if size > size_max {
            bail!("image width is too big, please reduce image width");
        }
        Ok(size)
    }

    #[must_use]
    pub fn get_terminal_size_u32() -> (u32, u32) {
        let (term_width, term_height) = viuer::terminal_size();
        (u32::from(term_width), u32::from(term_height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_cell_ratio_fits_portrait_cover_to_row_budget() {
        let xywh = Xywh::default();
        let portrait = DynamicImage::new_rgb8(30, 60);
        assert_eq!(
            xywh.calculate_xywh(100, 25, &portrait, None).unwrap(),
            (95, 14, 5, 10)
        );
        assert_eq!(
            xywh.calculate_xywh(100, 4, &portrait, None).unwrap(),
            (100, 3, 0, 0)
        );
    }

    #[test]
    fn kitty_cover_fits_terminal_dimensions_and_retains_source_width_limit() {
        let xywh = Xywh::default();
        let square = DynamicImage::new_rgb8(60, 60);
        let small_square = DynamicImage::new_rgb8(32, 32);
        let cell_aspect_ratio = Some(0.5);

        assert_eq!(
            xywh.calculate_xywh(127, 31, &square, cell_aspect_ratio)
                .unwrap(),
            (115, 17, 12, 12)
        );
        assert_eq!(
            xywh.calculate_xywh(255, 31, &square, cell_aspect_ratio)
                .unwrap(),
            (243, 17, 12, 12)
        );
        assert_eq!(
            xywh.calculate_xywh(255, 45, &square, cell_aspect_ratio)
                .unwrap(),
            (237, 25, 18, 18)
        );
        assert_eq!(
            xywh.calculate_xywh(255, 200, &small_square, cell_aspect_ratio)
                .unwrap(),
            (223, 138, 32, 32)
        );
    }

    #[test]
    fn kitty_cell_ratio_fits_short_terminals() {
        let xywh = Xywh::default();
        let square = DynamicImage::new_rgb8(60, 60);
        let cell_aspect_ratio = Some(0.625);

        assert_eq!(
            xywh.calculate_xywh(255, 31, &square, cell_aspect_ratio)
                .unwrap(),
            (246, 17, 9, 12)
        );
        assert_eq!(
            xywh.calculate_xywh(255, 25, &square, cell_aspect_ratio)
                .unwrap(),
            (247, 14, 8, 10)
        );
    }
}
